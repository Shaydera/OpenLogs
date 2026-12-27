use jpeg_encoder::{ColorType, Encoder, EncodingError};
use texpresso::Format;
use thiserror::Error;

const JPEG_QUALITY: u8 = 88;
/// The `BLP2` header's encodings.
const PALETTE: u8 = 1;
const DXT: u8 = 2;
const PALETTE_AT: usize = 148;
const PALETTE_BYTES: usize = 256 * 4;
/// Offsets and lengths of up to 16 sizes of the image, each half as wide as the one before.
const OFFSETS_AT: usize = 20;
const LENGTHS_AT: usize = 84;
const MAX_LEVELS: usize = 16;

#[derive(Debug, Error)]
pub enum TextureError {
    #[error("the texture is stored in an unknown format")]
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

enum Pixels<'a> {
    Dxt(Format),
    /// Blue, green, red and an unused byte for each colour.
    Palette(&'a [[u8; 4]]),
}

impl Pixels<'_> {
    fn stored_bytes(&self, width: usize, height: usize, alpha_bits: usize) -> usize {
        match self {
            Self::Dxt(format) => format.compressed_size(width, height),
            Self::Palette(_) => width * height + (width * height * alpha_bits).div_ceil(8),
        }
    }

    fn rgba(&self, data: &[u8], width: usize, height: usize, alpha_bits: usize) -> Vec<u8> {
        let mut rgba = vec![0; width * height * 4];
        match self {
            Self::Dxt(format) => {
                format.decompress(data, width, height, &mut rgba);
                if alpha_bits == 0 {
                    rgba.chunks_exact_mut(4)
                        .for_each(|pixel| pixel[3] = u8::MAX);
                }
            }
            Self::Palette(colors) => {
                let (indices, alphas) = data.split_at(width * height);
                for (at, pixel) in rgba.chunks_exact_mut(4).enumerate() {
                    let [blue, green, red, _] = colors[usize::from(indices[at])];
                    let alpha = alpha_at(alphas, at, alpha_bits);
                    pixel.copy_from_slice(&[red, green, blue, alpha]);
                }
            }
        }
        rgba
    }
}

/// The alpha of pixel `at`, whose lowest bits come first in each byte.
fn alpha_at(alphas: &[u8], at: usize, bits: usize) -> u8 {
    if bits == 0 {
        return u8::MAX;
    }
    let most = u8::MAX >> (8 - bits);
    let stored = alphas[at * bits / 8] >> (at * bits % 8) & most;
    stored * (u8::MAX / most)
}

/// The sizes the texture is stored in, largest first and never empty.
pub fn read_texture(blp: &[u8]) -> Result<Vec<Image>, TextureError> {
    if !blp.starts_with(b"BLP2") {
        return Err(TextureError::Format);
    }
    let Some(&[encoding, alpha_bits, alpha_kind]) = blp.get(8..11) else {
        return Err(TextureError::Truncated);
    };
    let pixels = match (encoding, alpha_bits, alpha_kind) {
        (PALETTE, 0 | 1 | 4 | 8, _) => {
            let palette = blp
                .get(PALETTE_AT..PALETTE_AT + PALETTE_BYTES)
                .ok_or(TextureError::Truncated)?;
            Pixels::Palette(palette.as_chunks().0)
        }
        (DXT, _, 0) => Pixels::Dxt(Format::Bc1),
        (DXT, _, 1) => Pixels::Dxt(Format::Bc2),
        (DXT, _, 7) => Pixels::Dxt(Format::Bc3),
        _ => return Err(TextureError::Format),
    };
    let alpha_bits = usize::from(alpha_bits);
    let field = |at: usize| {
        let bytes = blp.get(at..at + 4).ok_or(TextureError::Truncated)?;
        Ok::<_, TextureError>(u32::from_le_bytes(bytes.try_into().expect("four bytes")) as usize)
    };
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
            .filter(|data| data.len() >= pixels.stored_bytes(width, height, alpha_bits))
            .ok_or(TextureError::Truncated)?;
        levels.push(Image {
            width,
            height,
            rgba: pixels.rgba(data, width, height, alpha_bits),
        });
    }
    if levels.is_empty() {
        return Err(TextureError::Truncated);
    }
    Ok(levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: usize = 1;
    const BLUE: usize = 2;

    /// A texture in one size, whose header says how `pixels` are stored.
    fn blp([encoding, alpha_bits, alpha_kind]: [u8; 3], side: u8, pixels: &[u8]) -> Vec<u8> {
        let mut file = vec![0; PALETTE_AT];
        file[..4].copy_from_slice(b"BLP2");
        file[8..11].copy_from_slice(&[encoding, alpha_bits, alpha_kind]);
        (file[12], file[16]) = (side, side);
        if encoding == PALETTE {
            let mut palette = [0; PALETTE_BYTES];
            palette[RED * 4..][..4].copy_from_slice(&[0, 0, 255, 0]);
            palette[BLUE * 4..][..4].copy_from_slice(&[255, 0, 0, 0]);
            file.extend(palette);
        }
        let start = file.len() as u32;
        file[OFFSETS_AT..][..4].copy_from_slice(&start.to_le_bytes());
        file[LENGTHS_AT] = pixels.len() as u8;
        file.extend(pixels);
        file
    }

    #[test]
    fn a_palette_texture_has_its_colours_and_alpha() {
        let indices = [RED as u8, BLUE as u8, BLUE as u8, RED as u8];
        for (alpha_bits, stored, alphas) in [
            (0, vec![], [255; 4]),
            (1, vec![0b0101], [255, 0, 255, 0]),
            (4, vec![0x0F, 0x3F], [255, 0, 255, 51]),
            (8, vec![9, 8, 7, 6], [9, 8, 7, 6]),
        ] {
            let pixels = [&indices[..], &stored].concat();

            let image = &read_texture(&blp([PALETTE, alpha_bits, 8], 2, &pixels)).unwrap()[0];

            let [red, blue] = [[255, 0, 0], [0, 0, 255]];
            let expected = [red, blue, blue, red]
                .iter()
                .zip(alphas)
                .flat_map(|(&[r, g, b], alpha)| [r, g, b, alpha])
                .collect::<Vec<u8>>();
            assert_eq!(image.rgba, expected, "{alpha_bits} bits");
        }
    }

    #[test]
    fn a_palette_texture_that_ends_early_is_cut_off() {
        let without_alpha = blp([PALETTE, 8, 8], 2, &[1, 1, 1, 1]);

        assert!(matches!(
            read_texture(&without_alpha),
            Err(TextureError::Truncated)
        ));
    }

    #[test]
    fn a_dxt3_texture_keeps_its_transparency() {
        const DXT3: u8 = 1;
        let half_clear = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0];
        let red = [0, 0xF8, 0, 0, 0, 0, 0, 0];

        let image = &read_texture(&blp([DXT, 8, DXT3], 4, &[half_clear, red].concat())).unwrap()[0];

        assert_eq!(image.rgba[..4], [255, 0, 0, 255]);
        assert_eq!(image.rgba[60..], [255, 0, 0, 0]);
    }
}
