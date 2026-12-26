//! The game's building models: their parts, materials and props.

use std::ops::Range;

use crate::binary::{chunks, floats_at, numbers_u32, optional, required, u16_at, u32_at, vectors};
use crate::place::Place;
use crate::raid_maps::RaidMapError;

const MATERIAL_BYTES: usize = 64;
const TWO_SIDED: u32 = 4;
/// Shaders that show a second texture where the corners' strength lets it through.
const OVERLAY_SHADERS: [u32; 2] = [6, 13];
/// The shader that mixes four textures by the corners' weights.
const WEIGHTS_SHADER: u32 = 23;

const FLAGS_AT: usize = 60;
const LIQUID_IDS: u16 = 4;

const PART_INFO_BYTES: usize = 32;
const PROP_BYTES: usize = 40;
const PROP_SET_BYTES: usize = 32;
/// The upper byte of a prop's index holds flags.
const PROP_INDEX: u32 = 0x00FF_FFFF;

/// The chunks of a group file follow this header inside its `MOGP` chunk.
const HAS_COLORS: u32 = 4;
const HAS_SECOND_COLORS: u32 = 0x0100_0000;
const ADDED_LIGHT: u32 = 3;
pub(crate) const GROUP_HEADER_BYTES: usize = 68;
const BATCH_BYTES: usize = 24;
/// Flags of a group's triangles.
const DETAIL: u16 = 0x04;
const COLLIDES: u16 = 0x08;
const DRAWN: u16 = 0x20;
const WIDE_MATERIAL: u8 = 2;
/// A corner of this colour shows the texture as it is.
pub const PLAIN: [u8; 4] = [127, 127, 127, 255];
/// [`Corner::weights`] of a surface that shows its first texture alone.
pub(crate) const ONLY_THE_FIRST: [u8; 4] = [255, 0, 0, 0];

#[derive(Debug, Clone, PartialEq)]
pub struct Building {
    pub parts: Vec<Part>,
    pub materials: Vec<Material>,
    pub props: Vec<Prop>,
    /// The props of each set; a placed building shows some of the sets.
    pub prop_sets: Vec<Range<usize>>,
    /// Whether its parts give their liquids by ID; older buildings use another numbering.
    pub names_liquids: bool,
}

/// A group of the model and the box around it, in yards from the building's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub file: u32,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Texture files: one, two or four, as `mix` says.
    pub layers: Vec<u32>,
    pub mix: Mix,
    pub look: Look,
    pub two_sided: bool,
}

/// How a surface's textures come together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mix {
    Single,
    /// The first texture as strongly as the corner colour's fourth value; below it the first
    /// again, covered by the second where that one is not transparent.
    Overlay,
    /// Four textures, each as strong as [`Corner::weights`] says.
    Weights,
}

/// What a texture's transparency means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Look {
    /// Nothing: the surface has no holes.
    Solid,
    /// Transparent parts are holes.
    CutOut,
    Blend,
    /// The surface only adds light.
    Glow,
    /// The surface of a liquid, coloured by its corners where it has no texture.
    Liquid,
}

/// A small model that belongs to the building.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prop {
    pub file: u32,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// In yards, the last one upwards.
    pub at: [f32; 3],
    pub normal: [f32; 3],
    /// One place per texture.
    pub uvs: [[f32; 2]; 4],
    /// Red, green, blue and the strength for [`Mix::Overlay`].
    pub color: [u8; 4],
    pub weights: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub corners: [Corner; 3],
    /// Index into [`Building::materials`].
    pub material: usize,
}

impl Triangle {
    /// The triangle of a building that stands at `place`.
    pub fn placed(&self, place: &Place) -> Triangle {
        Triangle {
            corners: self.corners.map(|corner| Corner {
                at: place.apply(corner.at),
                normal: place.turn(corner.normal),
                ..corner
            }),
            material: self.material,
        }
    }
}

pub fn building(root: &[u8]) -> Result<Building, RaidMapError> {
    let materials = required(root, b"MOMT")?
        .chunks_exact(MATERIAL_BYTES)
        .map(|entry| material(&numbers_u32(entry)))
        .collect();
    // The files of the coarser levels follow those of the finest one.
    let parts = required(root, b"MOGI")?
        .chunks_exact(PART_INFO_BYTES)
        .zip(numbers_u32(required(root, b"GFID")?))
        .filter_map(|(info, file)| {
            Some(Part {
                file,
                min: floats_at(info, 4)?,
                max: floats_at(info, 16)?,
            })
        })
        .collect();
    let prop_files = numbers_u32(optional(root, b"MODI")?);
    let props = optional(root, b"MODD")?
        .chunks_exact(PROP_BYTES)
        .map(|entry| prop(entry, &prop_files).ok_or(RaidMapError::Truncated))
        .collect::<Result<_, _>>()?;
    let prop_sets = optional(root, b"MODS")?
        .chunks_exact(PROP_SET_BYTES)
        .filter_map(|entry| {
            let first = u32_at(entry, 20)? as usize;
            Some(first..first.saturating_add(u32_at(entry, 24)? as usize))
        })
        .collect();
    let flags = u16_at(optional(root, b"MOHD")?, FLAGS_AT).unwrap_or_default();
    Ok(Building {
        parts,
        materials,
        props,
        prop_sets,
        names_liquids: flags & LIQUID_IDS != 0,
    })
}

fn material(fields: &[u32]) -> Material {
    let (flags, shader, blend) = (fields[0], fields[1], fields[2]);
    let (mix, layers) = match shader {
        WEIGHTS_SHADER => (Mix::Weights, [6, 9, 10, 11].map(|at| fields[at]).to_vec()),
        shader if OVERLAY_SHADERS.contains(&shader) && fields[6] != 0 => {
            (Mix::Overlay, vec![fields[3], fields[6]])
        }
        _ => (Mix::Single, vec![fields[3]]),
    };
    Material {
        layers,
        mix,
        look: match blend {
            0 => Look::Solid,
            1 => Look::CutOut,
            ADDED_LIGHT => Look::Glow,
            _ => Look::Blend,
        },
        two_sided: flags & TWO_SIDED != 0,
    }
}

fn prop(entry: &[u8], files: &[u32]) -> Option<Prop> {
    let index = u32_at(entry, 0)? & PROP_INDEX;
    let [scale] = floats_at(entry, 32)?;
    Some(Prop {
        file: *files.get(index as usize)?,
        place: Place::moved(floats_at(entry, 4)?)
            .of(&Place::from_quaternion(floats_at(entry, 16)?))
            .of(&Place::scaled(scale)),
    })
}

/// The triangles of a group the game lets no unit pass, seen or not. Those it draws for show
/// alone, such as the bars of a grate, are not among them.
pub fn walkable_triangles(group: &[u8]) -> Result<Vec<[[f32; 3]; 3]>, RaidMapError> {
    let (_, data) = group_data(group)?;
    // One byte each for the flags and the material, or two where there are many materials.
    let kinds: Vec<(u16, bool)> = match optional(data, b"MPY2")? {
        [] => optional(data, b"MOPY")?
            .chunks_exact(2)
            .map(|kind| (u16::from(kind[0]), kind[1] == u8::MAX))
            .collect(),
        wide => wide
            .chunks_exact(4)
            .map(|kind| (u16::from(kind[0]), kind[2..] == [u8::MAX; 2]))
            .collect(),
    };
    if kinds.is_empty() {
        return Ok(Vec::new());
    }
    let places: Vec<[f32; 3]> = vectors(required(data, b"MOVT")?);
    group_indices(data)?
        .chunks_exact(3)
        .zip(kinds)
        .filter(|(_, (flags, has_no_material))| {
            *has_no_material || flags & COLLIDES != 0 || flags & (DRAWN | DETAIL) == DRAWN
        })
        .map(|(corners, _)| {
            let place = |corner: usize| {
                places
                    .get(corners[corner])
                    .copied()
                    .ok_or(RaidMapError::Truncated)
            };
            Ok([place(0)?, place(1)?, place(2)?])
        })
        .collect()
}

/// A group's header and its chunks.
fn group_data(group: &[u8]) -> Result<(&[u8], &[u8]), RaidMapError> {
    required(group, b"MOGP")?
        .split_at_checked(GROUP_HEADER_BYTES)
        .ok_or(RaidMapError::Truncated)
}

fn group_indices(data: &[u8]) -> Result<Vec<usize>, RaidMapError> {
    Ok(match optional(data, b"MOVX")? {
        [] => required(data, b"MOVI")?
            .chunks_exact(2)
            .map(|index| usize::from(u16::from_le_bytes([index[0], index[1]])))
            .collect(),
        wide => numbers_u32(wide)
            .into_iter()
            .map(|index| index as usize)
            .collect(),
    })
}

/// The triangles the game draws; those that only stop players belong to no batch.
pub fn group_triangles(group: &[u8]) -> Result<Vec<Triangle>, RaidMapError> {
    let (header, data) = group_data(group)?;
    let flags = u32_at(header, 8).ok_or(RaidMapError::Truncated)?;
    let batches = optional(data, b"MOBA")?;
    if batches.is_empty() {
        return Ok(Vec::new());
    }
    let corners = Corners::read(flags, data)?;
    let indices = group_indices(data)?;

    let mut triangles = Vec::new();
    for batch in batches.chunks_exact(BATCH_BYTES) {
        let first = u32_at(batch, 12).ok_or(RaidMapError::Truncated)? as usize;
        let count = usize::from(u16_at(batch, 16).ok_or(RaidMapError::Truncated)?);
        let material = if batch[22] & WIDE_MATERIAL != 0 {
            usize::from(u16_at(batch, 10).ok_or(RaidMapError::Truncated)?)
        } else {
            usize::from(batch[23])
        };
        let drawn = first
            .checked_add(count)
            .and_then(|end| indices.get(first..end))
            .ok_or(RaidMapError::Truncated)?;
        for at in drawn.chunks_exact(3) {
            let corners = corners
                .get(at[0])
                .zip(corners.get(at[1]))
                .zip(corners.get(at[2]))
                .map(|((a, b), c)| [a, b, c])
                .ok_or(RaidMapError::Truncated)?;
            triangles.push(Triangle { corners, material });
        }
    }
    Ok(triangles)
}

struct Corners {
    places: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<Vec<[f32; 2]>>,
    colors: Vec<[u8; 4]>,
    /// The second colour set; only its last part, an overlay's strength, is used.
    strengths: Vec<[u8; 4]>,
    weights: Vec<[u8; 4]>,
}

impl Corners {
    fn read(flags: u32, data: &[u8]) -> Result<Self, RaidMapError> {
        let (mut uvs, mut colors) = (Vec::new(), Vec::new());
        for chunk in chunks(data) {
            match chunk? {
                (name, data) if name == *b"MOTV" => uvs.push(vectors(data)),
                (name, data) if name == *b"MOCV" => colors.push(quads(data)),
                _ => {}
            }
        }
        let has_only_second = flags & (HAS_COLORS | HAS_SECOND_COLORS) == HAS_SECOND_COLORS;
        let mut colors = colors.into_iter();
        let first = if has_only_second { None } else { colors.next() };
        Ok(Self {
            places: vectors(required(data, b"MOVT")?),
            normals: vectors(optional(data, b"MONR")?),
            uvs,
            colors: first.unwrap_or_default(),
            strengths: colors.next().unwrap_or_default(),
            weights: quads(optional(data, b"MOC2")?),
        })
    }

    fn get(&self, index: usize) -> Option<Corner> {
        let color = |set: &[[u8; 4]]| set.get(index).copied().unwrap_or(PLAIN);
        let [blue, green, red, _] = color(&self.colors);
        let [_, _, _, strength] = color(&self.strengths);
        let first_uv = *self.uvs.first()?.get(index)?;
        Some(Corner {
            at: *self.places.get(index)?,
            normal: self.normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]),
            uvs: std::array::from_fn(|set| {
                let uvs = self.uvs.get(set).and_then(|uvs| uvs.get(index));
                uvs.copied().unwrap_or(first_uv)
            }),
            color: [red, green, blue, strength],
            weights: self
                .weights
                .get(index)
                .map_or(ONLY_THE_FIRST, |&[blue, green, red, _]| {
                    let rest = [red, green, blue]
                        .iter()
                        .fold(u8::MAX, |rest, &part| rest.saturating_sub(part));
                    [red, green, blue, rest]
                }),
        })
    }
}

/// The weights shared out among the `shown` layers so that they add up to 255.
pub fn shares(weights: [u8; 4], shown: [bool; 4]) -> [u8; 4] {
    let kept: [u8; 4] = std::array::from_fn(|layer| if shown[layer] { weights[layer] } else { 0 });
    let sum: u32 = kept.iter().copied().map(u32::from).sum();
    match sum {
        0 => {
            let first = shown.iter().position(|&shown| shown);
            std::array::from_fn(|layer| if first == Some(layer) { u8::MAX } else { 0 })
        }
        255 => kept,
        _ => kept.map(|weight| (f32::from(weight) * 255.0 / sum as f32).round() as u8),
    }
}

pub(crate) fn quads(data: &[u8]) -> Vec<[u8; 4]> {
    data.as_chunks().0.to_vec()
}
