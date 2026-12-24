//! The ground of a map tile: 256 square pieces with up to four textures each.

use std::array;
use std::cmp::Reverse;

use crate::binary::{chunks, floats_at, numbers_u32, optional, required, u16_at, u32_at, vectors};
use crate::building::{Corner, ONLY_THE_FIRST, PLAIN, quads, shares};
use crate::raid_maps::RaidMapError;

const HEADER_BYTES: usize = 128;
const FINE_HOLES: u32 = 0x1_0000;
const LAYER_BYTES: usize = 16;
const PACKED: u32 = 0x200;
/// Strengths of a layer: 64 rows of 64, from the north-west corner on.
const STRENGTHS: usize = 64 * 64;

pub(crate) const PIECE_YD: f32 = 100.0 / 3.0;
pub(crate) const SQUARES: usize = 8;
/// Corners alternate between a row of 9 and one of 8 in the middle of the squares.
const ROW_PAIR: usize = 17;
const CORNERS: usize = 145;

/// How often a ground texture repeats across a piece. [`Corner::uvs`] count these repeats, so
/// divided by this they are the place in [`Ground::weights`].
pub const GROUND_REPEATS: f32 = 8.0;

/// One piece of ground, in log coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Ground {
    /// Texture files, the four strongest if the piece has more.
    pub layers: Vec<u32>,
    /// How strong each layer is: 64 rows of 64 places, from the north-west corner on.
    pub weights: Vec<[u8; 4]>,
    pub corners: Vec<Corner>,
    pub triangles: Vec<[u32; 3]>,
}

/// The pieces of a tile, from its terrain and its texture file.
pub fn ground(terrain: &[u8], textures: &[u8]) -> Result<Vec<Ground>, RaidMapError> {
    let files = numbers_u32(required(textures, b"MDID")?);
    pieces(terrain)?
        .into_iter()
        .zip(pieces(textures)?)
        .map(|(terrain, textures)| piece(terrain, textures, &files))
        .collect()
}

pub(crate) fn pieces(file: &[u8]) -> Result<Vec<&[u8]>, RaidMapError> {
    chunks(file)
        .filter_map(|chunk| match chunk {
            Ok((name, data)) => (name == *b"MCNK").then_some(Ok(data)),
            Err(err) => Some(Err(err)),
        })
        .collect()
}

fn piece(terrain: &[u8], textures: &[u8], files: &[u32]) -> Result<Ground, RaidMapError> {
    let (header, data) = terrain
        .split_at_checked(HEADER_BYTES)
        .ok_or(RaidMapError::Truncated)?;
    let layers = optional(textures, b"MCLY")?;
    let layer_files = layers
        .chunks_exact(LAYER_BYTES)
        .map(|layer| files.get(u32_at(layer, 0)? as usize).copied())
        .collect::<Option<Vec<_>>>()
        .ok_or(RaidMapError::Truncated)?;
    let strengths = strengths(layers, optional(textures, b"MCAL")?)?;
    let kept = strongest(&strengths);
    Ok(Ground {
        weights: weights(&strengths, &kept),
        layers: kept.into_iter().map(|layer| layer_files[layer]).collect(),
        corners: corners(header, data)?,
        triangles: triangles(header).ok_or(RaidMapError::Truncated)?,
    })
}

/// The strengths of all layers; the first gets what the others leave.
fn strengths(layers: &[u8], stored: &[u8]) -> Result<Vec<Vec<u8>>, RaidMapError> {
    let mut rest = vec![u8::MAX; STRENGTHS];
    let mut strengths = Vec::new();
    for layer in layers.chunks_exact(LAYER_BYTES).skip(1) {
        let above = layer_strengths(layer, stored).ok_or(RaidMapError::Truncated)?;
        for (rest, above) in rest.iter_mut().zip(&above) {
            *rest = rest.saturating_sub(*above);
        }
        strengths.push(above);
    }
    if !layers.is_empty() {
        strengths.insert(0, rest);
    }
    Ok(strengths)
}

/// Indices of the up to four layers that show most.
fn strongest(strengths: &[Vec<u8>]) -> Vec<usize> {
    let total = |layer: &usize| -> u32 { strengths[*layer].iter().copied().map(u32::from).sum() };
    let mut layers: Vec<usize> = (0..strengths.len()).collect();
    layers.sort_by_key(|layer| Reverse(total(layer)));
    layers.truncate(4);
    layers.sort_unstable();
    layers
}

fn weights(strengths: &[Vec<u8>], kept: &[usize]) -> Vec<[u8; 4]> {
    (0..STRENGTHS)
        .map(|at| {
            let weight = |slot| {
                kept.get(slot)
                    .map_or(0, |&layer: &usize| strengths[layer][at])
            };
            shares(
                array::from_fn(weight),
                array::from_fn(|slot| slot < kept.len()),
            )
        })
        .collect()
}

fn layer_strengths(layer: &[u8], strengths: &[u8]) -> Option<Vec<u8>> {
    let from = strengths.get(u32_at(layer, 8)? as usize..)?;
    if u32_at(layer, 4)? & PACKED == 0 {
        return Some(from.get(..STRENGTHS)?.to_vec());
    }
    let mut from = from;
    let mut unpacked = Vec::with_capacity(STRENGTHS);
    while unpacked.len() < STRENGTHS {
        let (&run, rest) = from.split_first()?;
        let count = usize::from(run & 0x7F);
        if run & 0x80 != 0 {
            let (&strength, rest) = rest.split_first()?;
            unpacked.resize(unpacked.len() + count, strength);
            from = rest;
        } else {
            let (copied, rest) = rest.split_at_checked(count)?;
            unpacked.extend(copied);
            from = rest;
        }
    }
    unpacked.truncate(STRENGTHS);
    Some(unpacked)
}

fn corners(header: &[u8], data: &[u8]) -> Result<Vec<Corner>, RaidMapError> {
    let [north, west, height] = floats_at(header, 0x68).ok_or(RaidMapError::Truncated)?;
    let heights: Vec<[f32; 1]> = vectors(required(data, b"MCVT")?);
    let (normals, _) = required(data, b"MCNR")?.as_chunks::<3>();
    let colors = quads(optional(data, b"MCCV")?);
    (0..CORNERS)
        .map(|index| {
            let [down, right] = square_of(index);
            let normal = normals.get(index)?;
            let [blue, green, red, _] = colors.get(index).copied().unwrap_or(PLAIN);
            let square_yd = PIECE_YD / SQUARES as f32;
            Some(Corner {
                at: [
                    north - down * square_yd,
                    west - right * square_yd,
                    height + heights.get(index)?[0],
                ],
                normal: normal.map(|part| f32::from(part.cast_signed()) / f32::from(i8::MAX)),
                uvs: [[right, down].map(|squares| squares * GROUND_REPEATS / SQUARES as f32); 4],
                color: [red, green, blue, u8::MAX],
                weights: ONLY_THE_FIRST,
            })
        })
        .collect::<Option<_>>()
        .ok_or(RaidMapError::Truncated)
}

/// How many squares south and east of the piece's corner a corner lies.
fn square_of(index: usize) -> [f32; 2] {
    let (pair, at) = (index / ROW_PAIR, index % ROW_PAIR);
    match at.checked_sub(SQUARES + 1) {
        None => [pair as f32, at as f32],
        Some(middle) => [pair as f32 + 0.5, middle as f32 + 0.5],
    }
}

/// Four triangles around the middle of each square that is no hole.
fn triangles(header: &[u8]) -> Option<Vec<[u32; 3]>> {
    let fine = u32_at(header, 0)? & FINE_HOLES != 0;
    let fine_holes = u64::from(u32_at(header, 0x14)?) | u64::from(u32_at(header, 0x18)?) << 32;
    let coarse_holes = u16_at(header, 0x3C)?;
    let is_hole = |row: usize, col: usize| {
        if fine {
            fine_holes >> (row * SQUARES + col) & 1 != 0
        } else {
            coarse_holes >> (row / 2 * 4 + col / 2) & 1 != 0
        }
    };
    let mut triangles = Vec::new();
    for row in 0..SQUARES {
        for col in (0..SQUARES).filter(|&col| !is_hole(row, col)) {
            let north_west = (row * ROW_PAIR + col) as u32;
            let (north_east, middle) = (north_west + 1, north_west + 9);
            let (south_west, south_east) = (north_west + 17, north_west + 18);
            triangles.extend([
                [middle, north_east, north_west],
                [middle, south_east, north_east],
                [middle, south_west, south_east],
                [middle, north_west, south_west],
            ]);
        }
    }
    Some(triangles)
}
