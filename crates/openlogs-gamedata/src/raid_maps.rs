//! The replay's raid maps for games without map browser images: the game's own minimap tiles,
//! found through the raid's `Map` row and its WDT file, the map's list of tile files.

use std::collections::BTreeMap;

use serde::Serialize;
use thiserror::Error;

use crate::csv_columns::{CsvReadError, MissingColumn, numbers};

/// The Forever raids the replay has maps for: Hyjal Summit and The Barrow Deeps.
pub const FOREVER_RAIDS: &[u32] = &[2981, 3052];

/// A room below the ground of a raid, whose floor the replay shows instead of the raid's tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaidRoom {
    pub encounters: &'static [u32],
    /// The building model's root file, and the group that holds the room.
    pub building: u32,
    pub group: usize,
    /// Where the raid's terrain file places the building, in log coordinates.
    pub origin: [f32; 2],
    pub turned_deg: f32,
    /// Height in the building that lies above the floor and below the room's ceiling.
    pub cut_at: f32,
}

impl RaidRoom {
    /// A place in the building, in log coordinates.
    pub fn to_log(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.turned_deg.to_radians().sin_cos();
        let [north, west] = self.origin;
        [north + x * cos - y * sin, west + x * sin + y * cos]
    }
}

/// The Rootspire below Hyjal Summit: Council of Thorns and Nythus the Dreambound.
pub const FOREVER_ROOMS: &[RaidRoom] = &[RaidRoom {
    encounters: &[3347, 3348],
    building: 7385605,
    group: 0,
    origin: [-5050.55, 4870.05],
    turned_deg: 89.5,
    cut_at: -100.0,
}];

const GRID: usize = 64;
const TILE_YD: f32 = 1600.0 / 3.0;
/// Each tile's entry in the `MAID` chunk: eight file IDs, the minimap last.
const TILE_FILES_BYTES: usize = 8 * 4;
const MINIMAP_AT: usize = 7 * 4;

#[derive(Debug, Error)]
pub enum RaidMapError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
    #[error("the Map export has no map {0}")]
    UnknownRaid(u32),
    #[error("the map file is cut off")]
    Truncated,
    #[error("the map has no minimap tiles")]
    NoTiles,
    #[error("the building model has no {0} chunk")]
    MissingChunk(String),
}

/// A minimap image and the world it covers, in log coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapTile {
    pub file: u32,
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

/// Instance (`Map`) ID → the tiles of its map.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RaidMapTable {
    pub build: String,
    pub maps: BTreeMap<u32, Vec<MapTile>>,
    /// Encounter ID → the floor of its room, for the encounters of a [`RaidRoom`].
    pub rooms: BTreeMap<u32, MapTile>,
}

impl RaidMapTable {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("the raid map table serializes")
    }
}

/// Instance ID → its WDT file, for each of `raids`.
pub fn wdt_files(map_csv: &[u8], raids: &[u32]) -> Result<BTreeMap<u32, u32>, RaidMapError> {
    let files: BTreeMap<u32, u32> = numbers(map_csv, ["ID", "WdtFileDataID"])
        .map_err(CsvReadError::into_table_error::<RaidMapError>)?
        .into_iter()
        .map(|[id, file]| (id, file))
        .collect();
    raids
        .iter()
        .map(|&raid| {
            files
                .get(&raid)
                .map(|&file| (raid, file))
                .ok_or(RaidMapError::UnknownRaid(raid))
        })
        .collect()
}

pub fn minimap_tiles(wdt: &[u8]) -> Result<Vec<MapTile>, RaidMapError> {
    let files = chunk(wdt, b"MAID")?.ok_or(RaidMapError::NoTiles)?;
    if files.len() < GRID * GRID * TILE_FILES_BYTES {
        return Err(RaidMapError::Truncated);
    }
    let tiles: Vec<MapTile> = files
        .chunks_exact(TILE_FILES_BYTES)
        .take(GRID * GRID)
        .enumerate()
        .filter_map(|(at, entry)| {
            let file = u32_at(entry, MINIMAP_AT)?;
            (file != 0).then(|| tile(file, at % GRID, at / GRID))
        })
        .collect();
    if tiles.is_empty() {
        return Err(RaidMapError::NoTiles);
    }
    Ok(tiles)
}

/// The grid starts at the north-west corner; log x points north and y west, with 0 in its middle.
fn tile(file: u32, col: usize, row: usize) -> MapTile {
    let edge = |index: usize| (GRID as f32 / 2.0 - index as f32) * TILE_YD;
    MapTile {
        file,
        min_x: edge(row + 1),
        max_x: edge(row),
        min_y: edge(col + 1),
        max_y: edge(col),
    }
}

/// The data of the first chunk `name`; the file stores chunk names reversed.
pub(crate) fn chunk<'a>(
    mut file: &'a [u8],
    name: &[u8; 4],
) -> Result<Option<&'a [u8]>, RaidMapError> {
    while !file.is_empty() {
        let length = u32_at(file, 4).ok_or(RaidMapError::Truncated)? as usize;
        let (data, rest) = file[8..]
            .split_at_checked(length)
            .ok_or(RaidMapError::Truncated)?;
        if file[..4].iter().rev().eq(name) {
            return Ok(Some(data));
        }
        file = rest;
    }
    Ok(None)
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}
