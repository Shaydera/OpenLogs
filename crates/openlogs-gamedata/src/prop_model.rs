//! The game's small models (M2): what decorates a building or the ground, in its resting shape.

use std::collections::{BTreeMap, BTreeSet};

use crate::binary::{floats_at, numbers_u32, required, u16_at, u32_at};
use crate::building::Look;
use crate::raid_maps::RaidMapError;

/// These files do not reverse their chunk names as the others do.
const MODEL: &[u8; 4] = b"12DM";
const SKIN_FILES: &[u8; 4] = b"DIFS";
const TEXTURE_FILES: &[u8; 4] = b"DIXT";

pub(crate) const VERTICES_AT: usize = 60;
const COLORS_AT: usize = 72;
const TEXTURES_AT: usize = 80;
const WEIGHTS_AT: usize = 88;
const MATERIALS_AT: usize = 112;
const TEXTURE_LOOKUP_AT: usize = 128;
const WEIGHT_LOOKUP_AT: usize = 144;
const TEXTURE_BYTES: usize = 16;
pub(crate) const VERTEX_BYTES: usize = 48;
const TRACK_BYTES: usize = 20;
/// A color track, then the track of its strength.
const COLOR_BYTES: usize = 2 * TRACK_BYTES;
const TWO_SIDED: u16 = 4;

const SKIN_VERTICES_AT: usize = 4;
const SKIN_INDICES_AT: usize = 12;
const SKIN_MESHES_AT: usize = 28;
const SKIN_BATCHES_AT: usize = 36;
const MESH_BYTES: usize = 48;
const BATCH_BYTES: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct PropModel {
    /// The file that says which corners make up which part, for [`PropModel::parts`].
    pub skin: u32,
    data: Vec<u8>,
    textures: Vec<u32>,
    /// What each texture is for; 0 for one the file names itself.
    texture_kinds: Vec<u32>,
}

/// A piece of the model with one texture, in yards from the model's origin.
#[derive(Debug, Clone, PartialEq)]
pub struct PropPart {
    pub texture: u32,
    pub look: Look,
    pub two_sided: bool,
    /// 0 to 1, for the looks that let through what is behind them.
    pub strength: f32,
    pub places: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

pub fn prop_model(m2: &[u8]) -> Result<PropModel, RaidMapError> {
    let data = required(m2, MODEL)?;
    Ok(PropModel {
        skin: u32_at(required(m2, SKIN_FILES)?, 0).ok_or(RaidMapError::Truncated)?,
        data: data.to_vec(),
        textures: numbers_u32(required(m2, TEXTURE_FILES)?),
        texture_kinds: array(data, TEXTURES_AT, TEXTURE_BYTES)?
            .chunks_exact(TEXTURE_BYTES)
            .filter_map(|texture| u32_at(texture, 0))
            .collect(),
    })
}

/// Which corner of the file each corner of a part was.
pub(crate) type Origins = Vec<u16>;

impl PropModel {
    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    /// The model's parts in its own textures.
    pub fn parts(&self, skin: &[u8]) -> Result<Vec<PropPart>, RaidMapError> {
        self.parts_in(skin, &BTreeMap::new())
    }

    /// The model's parts; `textures` holds a file for each kind of texture that the model leaves open.
    pub fn parts_in(
        &self,
        skin: &[u8],
        textures: &BTreeMap<u32, u32>,
    ) -> Result<Vec<PropPart>, RaidMapError> {
        let parts = self.shown_parts(skin, textures, |_| true)?;
        Ok(parts.into_iter().map(|(part, _)| part).collect())
    }

    /// The parts whose number `shows` and that have a texture of their own and can be shown with it alone: a see-through
    /// effect with a second texture would be a sheet with hard edges.
    pub(crate) fn shown_parts(
        &self,
        skin: &[u8],
        textures: &BTreeMap<u32, u32>,
        shows: impl Fn(u16) -> bool,
    ) -> Result<Vec<(PropPart, Origins)>, RaidMapError> {
        let meshes = array(skin, SKIN_MESHES_AT, MESH_BYTES)?;
        let mut drawn = BTreeSet::new();
        let mut parts = Vec::new();
        for batch in array(skin, SKIN_BATCHES_AT, BATCH_BYTES)?.chunks_exact(BATCH_BYTES) {
            let mesh = usize::from(u16_at(batch, 4).ok_or(RaidMapError::Truncated)?);
            if !drawn.insert(mesh) {
                continue;
            }
            let mesh = meshes
                .get(mesh * MESH_BYTES..(mesh + 1) * MESH_BYTES)
                .ok_or(RaidMapError::Truncated)?;
            if !shows(u16_at(mesh, 0).ok_or(RaidMapError::Truncated)?) {
                continue;
            }
            let (part, origins) = self.part(skin, mesh, batch, textures)?;
            let textures = u16_at(batch, 14).ok_or(RaidMapError::Truncated)?;
            let is_effect = matches!(part.look, Look::Blend | Look::Glow) && textures > 1;
            if part.texture != 0 && part.strength > 0.0 && !is_effect {
                parts.push((part, origins));
            }
        }
        Ok(parts)
    }

    fn part(
        &self,
        skin: &[u8],
        mesh: &[u8],
        batch: &[u8],
        textures: &BTreeMap<u32, u32>,
    ) -> Result<(PropPart, Origins), RaidMapError> {
        let field = |entry: &[u8], at| u16_at(entry, at).ok_or(RaidMapError::Truncated);
        let vertices = array(&self.data, VERTICES_AT, VERTEX_BYTES)?;
        let materials = array(&self.data, MATERIALS_AT, 4)?;
        let lookup = array(&self.data, TEXTURE_LOOKUP_AT, 2)?;
        let skin_vertices = array(skin, SKIN_VERTICES_AT, 2)?;
        let skin_indices = array(skin, SKIN_INDICES_AT, 2)?;

        let material = usize::from(field(batch, 10)?) * 4;
        let texture = usize::from(field(lookup, usize::from(field(batch, 16)?) * 2)?);
        let mut part = PropPart {
            texture: self.texture(texture, textures)?,
            look: look(field(materials, material + 2)?),
            two_sided: field(materials, material)? & TWO_SIDED != 0,
            strength: self.strength(field(batch, 8)?, field(batch, 20)?),
            places: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            triangles: Vec::new(),
        };
        // The start is too short for big models, which count the overflows beside it.
        let first = usize::from(field(mesh, 2)?) << 16 | usize::from(field(mesh, 8)?);
        let count = usize::from(field(mesh, 10)?);
        let mut kept = BTreeMap::new();
        let mut origins = Vec::new();
        let mut corners = Vec::with_capacity(count);
        for at in first..first + count {
            let vertex = field(skin_vertices, usize::from(field(skin_indices, at * 2)?) * 2)?;
            let next = kept.len() as u32;
            let corner = *kept.entry(vertex).or_insert(next);
            if corner == next {
                origins.push(vertex);
                let entry = vertices
                    .get(usize::from(vertex) * VERTEX_BYTES..)
                    .ok_or(RaidMapError::Truncated)?;
                part.places
                    .push(floats_at(entry, 0).ok_or(RaidMapError::Truncated)?);
                part.normals
                    .push(floats_at(entry, 20).ok_or(RaidMapError::Truncated)?);
                part.uvs
                    .push(floats_at(entry, 32).ok_or(RaidMapError::Truncated)?);
            }
            corners.push(corner);
        }
        part.triangles = corners.as_chunks().0.to_vec();
        Ok((part, origins))
    }

    /// The file of a texture, 0 for one that is left open.
    fn texture(&self, slot: usize, open: &BTreeMap<u32, u32>) -> Result<u32, RaidMapError> {
        match self.texture_kinds.get(slot) {
            Some(kind) if *kind != 0 => Ok(open.get(kind).copied().unwrap_or(0)),
            _ => self
                .textures
                .get(slot)
                .copied()
                .ok_or(RaidMapError::Truncated),
        }
    }

    fn strength(&self, color: u16, weight: u16) -> f32 {
        let of_color = || {
            let colors = array(&self.data, COLORS_AT, COLOR_BYTES).ok()?;
            self.resting_value(colors.get(usize::from(color) * COLOR_BYTES + TRACK_BYTES..)?)
        };
        let of_weight = || {
            let lookup = array(&self.data, WEIGHT_LOOKUP_AT, 2).ok()?;
            let weight = usize::from(u16_at(lookup, usize::from(weight) * 2)?);
            let weights = array(&self.data, WEIGHTS_AT, TRACK_BYTES).ok()?;
            self.resting_value(weights.get(weight * TRACK_BYTES..)?)
        };
        of_color().unwrap_or(1.0) * of_weight().unwrap_or(1.0)
    }

    /// The first value of a track's first animation; `None` for a track without values.
    fn resting_value(&self, track: &[u8]) -> Option<f32> {
        let animations = u32_at(track, 16)? as usize;
        if u32_at(track, 12)? == 0 || u32_at(&self.data, animations)? == 0 {
            return None;
        }
        let value = u16_at(&self.data, u32_at(&self.data, animations + 4)? as usize)?;
        Some((f32::from(value.cast_signed()) / f32::from(i16::MAX)).clamp(0.0, 1.0))
    }
}

fn look(blend: u16) -> Look {
    match blend {
        0 => Look::Solid,
        1 => Look::CutOut,
        3 | 4 | 7 => Look::Glow,
        _ => Look::Blend,
    }
}

/// The entries of an array whose count and offset stand at `at`.
pub(crate) fn array(file: &[u8], at: usize, entry_bytes: usize) -> Result<&[u8], RaidMapError> {
    let field = |at| Some(u32_at(file, at)? as usize);
    field(at)
        .zip(field(at + 4))
        .and_then(|(count, offset)| {
            let end = count.checked_mul(entry_bytes)?.checked_add(offset)?;
            file.get(offset..end)
        })
        .ok_or(RaidMapError::Truncated)
}
