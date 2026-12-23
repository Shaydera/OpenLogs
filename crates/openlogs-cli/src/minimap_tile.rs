use crate::texture::{TextureError, read_texture};

/// The minimap texture `blp` as a JPEG; `None` for a tile of one flat colour, which shows no map.
pub fn tile_jpeg(blp: &[u8]) -> Result<Option<Vec<u8>>, TextureError> {
    let tile = read_texture(blp)?.swap_remove(0);
    let mut pixels = tile.rgba.chunks_exact(4);
    let first = pixels.next();
    if pixels.all(|pixel| Some(pixel) == first) {
        return Ok(None);
    }
    tile.jpeg().map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DXT: u8 = 2;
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
        assert!(matches!(tile_jpeg(&paletted), Err(TextureError::Format)));

        let whole = blp(DXT, [0, RED], [BLUE, 0]);
        let cut_off = &whole[..whole.len() - 1];
        assert!(matches!(tile_jpeg(cut_off), Err(TextureError::Truncated)));
    }
}
