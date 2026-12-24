use jpeg_encoder::{ColorType, Encoder, EncodingError};
use texpresso::Format;
use thiserror::Error;

const JPEG_QUALITY: u8 = 88;
/// The `BLP2` header's encoding for DXT textures.
const DXT: u8 = 2;
/// Offsets and lengths of up to 16 sizes of the image, each half as wide as the one before.
const OFFSETS_AT: usize = 20;
const LENGTHS_AT: usize = 84;
const MAX_LEVELS: usize = 16;

#[derive(Debug, Error)]
pub enum TextureError {
    #[error("the texture is neither DXT1 nor DXT5")]
    Format,
    #[error("the texture is cut off")]
    Truncated,
    #[error("the image could not be written as JPEG: {0}")]
    Jpeg(#[from] EncodingError),
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn jpeg(&self) -> Result<Vec<u8>, TextureError> {
        let side = |side: usize| u16::try_from(side).map_err(|_| TextureError::Format);
        let mut jpeg = Vec::new();
        Encoder::new(&mut jpeg, JPEG_QUALITY).encode(
            &self.rgba,
            side(self.width)?,
            side(self.height)?,
            ColorType::Rgba,
        )?;
        Ok(jpeg)
    }
}

/// The sizes the texture is stored in, largest first and never empty.
pub fn read_texture(blp: &[u8]) -> Result<Vec<Image>, TextureError> {
    let format = match (blp.get(8), blp.get(10)) {
        (Some(&DXT), Some(0)) => Format::Bc1,
        (Some(&DXT), Some(7)) => Format::Bc3,
        _ => return Err(TextureError::Format),
    };
    if !blp.starts_with(b"BLP2") {
        return Err(TextureError::Format);
    }
    let field = |at: usize| {
        let bytes = blp.get(at..at + 4).ok_or(TextureError::Truncated)?;
        Ok::<_, TextureError>(u32::from_le_bytes(bytes.try_into().expect("four bytes")) as usize)
    };
    let has_alpha = blp.get(9).is_some_and(|&bits| bits > 0);
    let (full_width, full_height) = (field(12)?, field(16)?);
    let mut levels = Vec::new();
    for level in 0..MAX_LEVELS {
        let (offset, length) = (
            field(OFFSETS_AT + level * 4)?,
            field(LENGTHS_AT + level * 4)?,
        );
        if length == 0 {
            break;
        }
        let (width, height) = ((full_width >> level).max(1), (full_height >> level).max(1));
        let data = offset
            .checked_add(length)
            .and_then(|end| blp.get(offset..end))
            .filter(|data| data.len() >= format.compressed_size(width, height))
            .ok_or(TextureError::Truncated)?;
        let mut rgba = vec![0; width * height * 4];
        format.decompress(data, width, height, &mut rgba);
        if !has_alpha {
            rgba.chunks_exact_mut(4)
                .for_each(|pixel| pixel[3] = u8::MAX);
        }
        levels.push(Image {
            width,
            height,
            rgba,
        });
    }
    if levels.is_empty() {
        return Err(TextureError::Truncated);
    }
    Ok(levels)
}
