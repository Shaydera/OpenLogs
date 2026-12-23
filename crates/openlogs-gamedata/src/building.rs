//! The game's building models: the triangles of a room below ground, where a minimap shows only
//! the surface.

use crate::raid_maps::{RaidMapError, chunk, u32_at};

const MATERIAL_BYTES: usize = 64;
const BLEND_MODE_AT: usize = 8;
const TEXTURE_AT: usize = 12;
const CUT_OUT: u32 = 1;

/// The chunks of a group file follow this header inside its `MOGP` chunk.
const GROUP_HEADER_BYTES: usize = 68;
const BATCH_BYTES: usize = 24;
const WIDE_MATERIAL: u8 = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Building {
    /// The file of each group, a part of the model.
    pub groups: Vec<u32>,
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub texture: u32,
    /// The texture's transparent parts are holes.
    pub cut_out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Yards from the building's origin, the last one upwards.
    pub at: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub corners: [Corner; 3],
    /// Index into [`Building::materials`].
    pub material: usize,
}

pub fn building(root: &[u8]) -> Result<Building, RaidMapError> {
    let materials = required(root, b"MOMT")?
        .chunks_exact(MATERIAL_BYTES)
        .filter_map(|entry| {
            Some(Material {
                texture: u32_at(entry, TEXTURE_AT)?,
                cut_out: u32_at(entry, BLEND_MODE_AT)? == CUT_OUT,
            })
        })
        .collect();
    let groups = required(root, b"GFID")?
        .chunks_exact(4)
        .filter_map(|entry| u32_at(entry, 0))
        .collect();
    Ok(Building { groups, materials })
}

/// The triangles the game draws; those that only stop players belong to no batch.
pub fn group_triangles(group: &[u8]) -> Result<Vec<Triangle>, RaidMapError> {
    let data = required(group, b"MOGP")?
        .get(GROUP_HEADER_BYTES..)
        .ok_or(RaidMapError::Truncated)?;
    let indices: Vec<usize> = required(data, b"MOVI")?
        .chunks_exact(2)
        .map(|index| usize::from(u16::from_le_bytes([index[0], index[1]])))
        .collect();
    let places = vectors::<3>(required(data, b"MOVT")?);
    let uvs = vectors::<2>(required(data, b"MOTV")?);
    let corner = |index: usize| {
        Some(Corner {
            at: *places.get(index)?,
            uv: *uvs.get(index)?,
        })
    };

    let mut triangles = Vec::new();
    for batch in required(data, b"MOBA")?.chunks_exact(BATCH_BYTES) {
        let first = u32_at(batch, 12).ok_or(RaidMapError::Truncated)? as usize;
        let count = usize::from(u16::from_le_bytes([batch[16], batch[17]]));
        let material = if batch[22] & WIDE_MATERIAL != 0 {
            usize::from(u16::from_le_bytes([batch[10], batch[11]]))
        } else {
            usize::from(batch[23])
        };
        let drawn = first
            .checked_add(count)
            .and_then(|end| indices.get(first..end))
            .ok_or(RaidMapError::Truncated)?;
        for at in drawn.chunks_exact(3) {
            let corners = corner(at[0])
                .zip(corner(at[1]))
                .zip(corner(at[2]))
                .map(|((a, b), c)| [a, b, c])
                .ok_or(RaidMapError::Truncated)?;
            triangles.push(Triangle { corners, material });
        }
    }
    Ok(triangles)
}

fn required<'a>(file: &'a [u8], name: &'static [u8; 4]) -> Result<&'a [u8], RaidMapError> {
    chunk(file, name)?
        .ok_or_else(|| RaidMapError::MissingChunk(String::from_utf8_lossy(name).into_owned()))
}

fn vectors<const N: usize>(data: &[u8]) -> Vec<[f32; N]> {
    data.chunks_exact(N * 4)
        .map(|entry| {
            std::array::from_fn(|axis| {
                let at = axis * 4;
                f32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]])
            })
        })
        .collect()
}
