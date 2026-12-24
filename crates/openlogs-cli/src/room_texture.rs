use crate::texture::{Image, TextureError, read_texture};

/// A texture as the 3D view needs it: JPEGs have no transparency, so that is an image of its own.
pub struct RoomTexture {
    pub color: Image,
    /// White where the texture is opaque; only for textures with transparent parts.
    pub mask: Option<Image>,
}

/// The texture in its largest stored size of at most `max_side` pixels.
pub fn room_texture(
    blp: &[u8],
    max_side: usize,
    needs_mask: bool,
) -> Result<RoomTexture, TextureError> {
    let mut sizes = read_texture(blp)?;
    let fitting = sizes
        .iter()
        .position(|size| size.width.max(size.height) <= max_side)
        .unwrap_or(sizes.len() - 1);
    let color = sizes.swap_remove(fitting);
    let mask = (needs_mask && color.rgba.chunks_exact(4).any(|pixel| pixel[3] != u8::MAX))
        .then(|| alpha_of(&color));
    Ok(RoomTexture { color, mask })
}

fn alpha_of(image: &Image) -> Image {
    Image {
        rgba: image
            .rgba
            .chunks_exact(4)
            .flat_map(|pixel| [pixel[3], pixel[3], pixel[3], u8::MAX])
            .collect(),
        ..*image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DXT5: u8 = 7;
    const RED: [u8; 2] = [0, 0xF8];

    /// A one-colour texture of `side` pixels and its smaller sizes down to 4 pixels, all as
    /// transparent as `alpha` says.
    fn blp(side: usize, alpha: u8) -> Vec<u8> {
        let mut file = vec![0; 148];
        file[..4].copy_from_slice(b"BLP2");
        file[8..11].copy_from_slice(&[2, 8, DXT5]);
        file[12..16].copy_from_slice(&(side as u32).to_le_bytes());
        file[16..20].copy_from_slice(&(side as u32).to_le_bytes());
        let mut level = 0;
        while side >> level >= 4 {
            let blocks = (side >> level) / 4;
            let start = file.len() as u32;
            for _ in 0..blocks * blocks {
                file.extend([alpha, alpha, 0, 0, 0, 0, 0, 0]);
                file.extend([RED[0], RED[1], 0, 0, 0, 0, 0, 0]);
            }
            let length = file.len() as u32 - start;
            file[20 + level * 4..24 + level * 4].copy_from_slice(&start.to_le_bytes());
            file[84 + level * 4..88 + level * 4].copy_from_slice(&length.to_le_bytes());
            level += 1;
        }
        file
    }

    #[test]
    fn transparent_pixels_keep_their_colour() {
        let texture = room_texture(&blp(8, 0), 512, true).unwrap();

        assert_eq!(texture.color.rgba[..3], [255, 0, 0]);
        assert_eq!(texture.mask.unwrap().rgba[..3], [0, 0, 0]);
    }

    #[test]
    fn an_opaque_texture_has_no_mask() {
        assert!(
            room_texture(&blp(8, 255), 512, true)
                .unwrap()
                .mask
                .is_none()
        );
    }

    #[test]
    fn a_large_texture_shrinks_to_the_limit() {
        let texture = room_texture(&blp(1024, 255), 512, false).unwrap();

        assert_eq!((texture.color.width, texture.color.height), (512, 512));
    }

    #[test]
    fn a_texture_stored_without_transparency_has_no_mask() {
        const DXT1: u8 = 0;
        const ALL_IN_THE_FOURTH_COLOUR: [u8; 4] = [0xFF; 4];
        let mut file = blp(4, 255);
        file.truncate(148);
        file[9..11].copy_from_slice(&[0, DXT1]);
        file[84] = 8;
        file.extend([0, 0, 0, 0]);
        file.extend(ALL_IN_THE_FOURTH_COLOUR);

        assert!(room_texture(&file, 512, true).unwrap().mask.is_none());
    }
}
