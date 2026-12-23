use jpeg_encoder::{ColorType, Encoder, EncodingError};
use texpresso::Format;
use thiserror::Error;

const JPEG_QUALITY: u8 = 88;
/// The `BLP2` header's encoding for DXT textures.
const DXT: u8 = 2;
/// The `BLP2` header's alpha type for DXT1.
const DXT1: u8 = 0;

#[derive(Debug, Error)]
pub enum TileError {
    #[error("the tile is no DXT1 texture")]
    Format,
    #[error("the tile is cut off")]
    Truncated,
    #[error("the tile could not be written as JPEG: {0}")]
    Jpeg(#[from] EncodingError),
}

/// The minimap texture `blp` as a JPEG; `None` for a tile of one flat colour, which shows no map.
pub fn tile_jpeg(blp: &[u8]) -> Result<Option<Vec<u8>>, TileError> {
    if !blp.starts_with(b"BLP2") || blp.get(8) != Some(&DXT) || blp.get(10) != Some(&DXT1) {
        return Err(TileError::Format);
    }
    let field = |at: usize| {
        let bytes = blp.get(at..at + 4).ok_or(TileError::Truncated)?;
        Ok::<_, TileError>(u32::from_le_bytes(bytes.try_into().expect("four bytes")) as usize)
    };
    let side = |at: usize| u16::try_from(field(at)?).map_err(|_| TileError::Format);
    let (width, height) = (side(12)?, side(16)?);
    let (offset, length) = (field(20)?, field(84)?);
    let texture = offset
        .checked_add(length)
        .and_then(|end| blp.get(offset..end))
        .ok_or(TileError::Truncated)?;
    let (columns, rows) = (usize::from(width), usize::from(height));
    if texture.len() < Format::Bc1.compressed_size(columns, rows) {
        return Err(TileError::Truncated);
    }

    let mut rgba = vec![0; columns * rows * 4];
    Format::Bc1.decompress(texture, columns, rows, &mut rgba);
    let mut pixels = rgba.chunks_exact(4);
    let first = pixels.next().ok_or(TileError::Format)?;
    if pixels.all(|pixel| pixel == first) {
        return Ok(None);
    }
    let mut jpeg = Vec::new();
    Encoder::new(&mut jpeg, JPEG_QUALITY).encode(&rgba, width, height, ColorType::Rgba)?;
    Ok(Some(jpeg))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u8 = 0xF8;
    const BLUE: u8 = 0x1F;

    /// An 8 × 4 texture of two one-colour blocks.
    fn blp(encoding: u8, left: [u8; 2], right: [u8; 2]) -> Vec<u8> {
        let mut file = vec![0; 148];
        file[..4].copy_from_slice(b"BLP2");
        file[8] = encoding;
        for (at, value) in [(12, 8u32), (16, 4), (20, 148), (84, 16)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for [low, high] in [left, right] {
            file.extend([low, high, 0, 0, 0, 0, 0, 0]);
        }
        file
    }

    #[test]
    fn a_flat_tile_needs_no_image() {
        assert!(tile_jpeg(&blp(DXT, [0, RED], [0, RED])).unwrap().is_none());
    }

    #[test]
    fn a_tile_becomes_a_jpeg() {
        let jpeg = tile_jpeg(&blp(DXT, [0, RED], [BLUE, 0])).unwrap().unwrap();
        assert_eq!(jpeg[..2], [0xFF, 0xD8]);
    }

    #[test]
    fn a_texture_that_cannot_be_read_is_refused() {
        let paletted = blp(1, [0, RED], [BLUE, 0]);
        assert!(matches!(tile_jpeg(&paletted), Err(TileError::Format)));

        let whole = blp(DXT, [0, RED], [BLUE, 0]);
        let cut_off = &whole[..whole.len() - 1];
        assert!(matches!(tile_jpeg(cut_off), Err(TileError::Truncated)));
    }
}
