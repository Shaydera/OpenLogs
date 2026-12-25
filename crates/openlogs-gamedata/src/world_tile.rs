//! What stands on a map: the files of its tiles and the buildings and props placed on them.

use std::collections::BTreeSet;

use crate::binary::{floats_at, numbers_u32, optional, required, u16_at, u32_at};
use crate::place::{Axis, Place};
use crate::raid_maps::{GRID, RaidMapError, TILE_FILES_BYTES, TILE_YD};

const TERRAIN_AT: usize = 0;
const OBJECTS_AT: usize = 4;
const TEXTURES_AT: usize = 3 * 4;
/// Map flags whose terrain stores its texture strengths in whole bytes.
const BIG_ALPHA: u32 = 0x84;

const BUILDING_BYTES: usize = 64;
const PROP_BYTES: usize = 36;
const SETS_FROM_LIST: u16 = 0x80;
const HAS_SCALE: u16 = 4;
const SCALE_UNIT: f32 = 1024.0;

/// Placements count from the map's north-west corner, the log from its middle.
const CORNER_YD: f32 = GRID as f32 / 2.0 * TILE_YD;

/// The files of one tile of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileFiles {
    pub terrain: u32,
    pub objects: u32,
    pub textures: u32,
}

/// A model on the map, in log coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub file: u32,
    pub place: Place,
    /// Which of a building's prop sets are shown.
    pub prop_sets: Vec<usize>,
    /// The box around a building; a prop's holds only its position.
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// The tiles within `radius` yards north, south, west or east of `centre`.
pub fn tiles_around(
    wdt: &[u8],
    centre: [f32; 2],
    radius: f32,
) -> Result<Vec<TileFiles>, RaidMapError> {
    let files = required(wdt, b"MAID")?;
    let index = |yards: f32| ((CORNER_YD - yards) / TILE_YD).clamp(0.0, GRID as f32 - 1.0) as usize;
    let span = |middle: f32| index(middle + radius)..=index(middle - radius);
    let mut tiles = Vec::new();
    for row in span(centre[0]) {
        for col in span(centre[1]) {
            let entry = files
                .get((row * GRID + col) * TILE_FILES_BYTES..)
                .ok_or(RaidMapError::Truncated)?;
            let file = |at| u32_at(entry, at).ok_or(RaidMapError::Truncated);
            let tile = TileFiles {
                terrain: file(TERRAIN_AT)?,
                objects: file(OBJECTS_AT)?,
                textures: file(TEXTURES_AT)?,
            };
            if tile.terrain != 0 {
                tiles.push(tile);
            }
        }
    }
    Ok(tiles)
}

pub fn has_big_alpha(wdt: &[u8]) -> Result<bool, RaidMapError> {
    let flags = u32_at(required(wdt, b"MPHD")?, 0).ok_or(RaidMapError::Truncated)?;
    Ok(flags & BIG_ALPHA != 0)
}

/// The buildings of the tiles' object files; one that several tiles list comes once.
pub fn placed_buildings(tiles: &[Vec<u8>]) -> Result<Vec<Placed>, RaidMapError> {
    let mut seen = BTreeSet::new();
    let mut placed = Vec::new();
    for tile in tiles {
        let listed_sets = ListedSets::read(tile)?;
        for entry in optional(tile, b"MODF")?.chunks_exact(BUILDING_BYTES) {
            let (id, building) =
                building_entry(entry, &listed_sets, CORNER_YD).ok_or(RaidMapError::Truncated)?;
            if seen.insert(id) {
                placed.push(building);
            }
        }
    }
    Ok(placed)
}

/// The building a map without tiles consists of, which its map file places from the middle.
pub fn map_building(wdt: &[u8]) -> Result<Option<Placed>, RaidMapError> {
    let listed_sets = ListedSets::read(wdt)?;
    optional(wdt, b"MODF")?
        .chunks_exact(BUILDING_BYTES)
        .next()
        .map(|entry| {
            let (_, building) =
                building_entry(entry, &listed_sets, 0.0).ok_or(RaidMapError::Truncated)?;
            Ok(building)
        })
        .transpose()
}

/// The props of the tiles' object files; one that several tiles list comes once.
pub fn placed_props(tiles: &[Vec<u8>]) -> Result<Vec<Placed>, RaidMapError> {
    let mut seen = BTreeSet::new();
    let mut placed = Vec::new();
    for tile in tiles {
        for entry in optional(tile, b"MDDF")?.chunks_exact(PROP_BYTES) {
            let (id, prop) = prop_entry(entry).ok_or(RaidMapError::Truncated)?;
            if seen.insert(id) {
                placed.push(prop);
            }
        }
    }
    Ok(placed)
}

/// `corner` is how far north and west of the map's middle the entry's positions start.
fn building_entry(entry: &[u8], listed: &ListedSets, corner: f32) -> Option<(u32, Placed)> {
    let [low_west, bottom, low_north, high_west, top, high_north] = floats_at(entry, 32)?;
    let flags = u16_at(entry, 56)?;
    let set = usize::from(u16_at(entry, 58)?);
    let scale = if flags & HAS_SCALE != 0 {
        f32::from(u16_at(entry, 62)?) / SCALE_UNIT
    } else {
        1.0
    };
    let mut prop_sets = if flags & SETS_FROM_LIST != 0 {
        listed.get(set)?
    } else {
        vec![set]
    };
    if !prop_sets.contains(&0) {
        prop_sets.insert(0, 0);
    }
    let placed = Placed {
        file: u32_at(entry, 0)?,
        place: place(floats_at(entry, 8)?, floats_at(entry, 20)?, scale, corner),
        prop_sets,
        min: [corner - high_north, corner - high_west, bottom],
        max: [corner - low_north, corner - low_west, top],
    };
    Some((u32_at(entry, 4)?, placed))
}

fn prop_entry(entry: &[u8]) -> Option<(u32, Placed)> {
    let scale = f32::from(u16_at(entry, 32)?) / SCALE_UNIT;
    let place = place(
        floats_at(entry, 8)?,
        floats_at(entry, 20)?,
        scale,
        CORNER_YD,
    );
    let placed = Placed {
        file: u32_at(entry, 0)?,
        place,
        prop_sets: Vec::new(),
        min: place.position(),
        max: place.position(),
    };
    Some((u32_at(entry, 4)?, placed))
}

/// The files keep the height second and turn around axes of their own.
fn place([west, height, north]: [f32; 3], turned: [f32; 3], scale: f32, corner: f32) -> Place {
    Place::turned(Axis::X, 90.0)
        .of(&Place::turned(Axis::Y, 90.0))
        .of(&Place::moved([corner - west, height, corner - north]))
        .of(&Place::turned(Axis::Y, turned[1] - 270.0))
        .of(&Place::turned(Axis::Z, -turned[0]))
        .of(&Place::turned(Axis::X, turned[2] - 90.0))
        .of(&Place::scaled(scale))
}

/// Prop sets of buildings that show more than one of their own.
struct ListedSets {
    sets: Vec<usize>,
    /// First and last index into `sets`.
    ranges: Vec<(usize, usize)>,
}

impl ListedSets {
    fn read(tile: &[u8]) -> Result<Self, RaidMapError> {
        let sets = optional(tile, b"MWDS")?
            .chunks_exact(2)
            .map(|set| usize::from(u16::from_le_bytes([set[0], set[1]])))
            .collect();
        let ranges = numbers_u32(optional(tile, b"MWDR")?)
            .chunks_exact(2)
            .map(|range| (range[0] as usize, range[1] as usize))
            .collect();
        Ok(Self { sets, ranges })
    }

    fn get(&self, index: usize) -> Option<Vec<usize>> {
        let &(first, last) = self.ranges.get(index)?;
        Some(self.sets.get(first..=last)?.to_vec())
    }
}
