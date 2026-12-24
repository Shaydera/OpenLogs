//! The surfaces of water, venom and other liquids in buildings and on the ground.

use std::collections::BTreeMap;

use crate::binary::{floats_at, optional, required, u16_at, u32_at};
use crate::building::GROUP_HEADER_BYTES;
use crate::csv_columns::{CsvReadError, numbers, signed};
use crate::raid_maps::RaidMapError;
use crate::terrain::{PIECE_YD, SQUARES, pieces};

const SQUARE_YD: f32 = PIECE_YD / SQUARES as f32;

const KIND_AT: usize = 52;
const HEIGHTS_AT: usize = 30;
const HEIGHT_BYTES: usize = 8;
/// The lower bits of a square's flags, all set where the liquid leaves it out.
const DRY: u8 = 0x0F;

const PIECE_ENTRY_BYTES: usize = 12;
const GROUND_LIQUID_BYTES: usize = 24;

/// A liquid's surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Liquid {
    /// `LiquidType` ID.
    pub kind: u32,
    /// The corners of each square in the order around it, in yards, the last part upwards.
    pub squares: Vec<[[f32; 3]; 4]>,
}

/// What a liquid looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiquidKind {
    pub texture: Option<u32>,
    /// Red, green and blue on the game's minimap.
    pub color: [u8; 3],
}

/// The liquid in a building's part, from the building's origin. Its `kind` is an ID only if
/// [`crate::Building::names_liquids`].
pub fn group_liquid(group: &[u8]) -> Result<Option<Liquid>, RaidMapError> {
    let (header, data) = required(group, b"MOGP")?
        .split_at_checked(GROUP_HEADER_BYTES)
        .ok_or(RaidMapError::Truncated)?;
    let liquid = optional(data, b"MLIQ")?;
    if liquid.is_empty() {
        return Ok(None);
    }
    let squares = group_squares(liquid).ok_or(RaidMapError::Truncated)?;
    Ok(Some(Liquid {
        kind: u32_at(header, KIND_AT).ok_or(RaidMapError::Truncated)?,
        squares,
    }))
}

fn group_squares(liquid: &[u8]) -> Option<Vec<[[f32; 3]; 4]>> {
    let count = |index: usize| Some(u32_at(liquid, index * 4)? as usize);
    let (corner_cols, corner_rows, cols, rows) = (count(0)?, count(1)?, count(2)?, count(3)?);
    let [x, y, _] = floats_at(liquid, 16)?;
    let heights_bytes = corner_cols
        .checked_mul(corner_rows)?
        .checked_mul(HEIGHT_BYTES)?;
    let (heights, flags) = liquid.get(HEIGHTS_AT..)?.split_at_checked(heights_bytes)?;
    let corner = |col: usize, row: usize| {
        let [height] = floats_at(heights, (row * corner_cols + col) * HEIGHT_BYTES + 4)?;
        Some([
            x + col as f32 * SQUARE_YD,
            y + row as f32 * SQUARE_YD,
            height,
        ])
    };
    let mut squares = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            if flags.get(row * cols + col)? & DRY != DRY {
                squares.push([
                    corner(col, row)?,
                    corner(col + 1, row)?,
                    corner(col + 1, row + 1)?,
                    corner(col, row + 1)?,
                ]);
            }
        }
    }
    Some(squares)
}

/// The liquids on a tile's ground, in log coordinates. Each lies level at its highest place.
pub fn ground_liquids(terrain: &[u8]) -> Result<Vec<Liquid>, RaidMapError> {
    let liquids = optional(terrain, b"MH2O")?;
    if liquids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for (index, piece) in pieces(terrain)?.into_iter().enumerate() {
        found.extend(piece_liquids(liquids, index, piece).ok_or(RaidMapError::Truncated)?);
    }
    Ok(found)
}

fn piece_liquids(liquids: &[u8], index: usize, piece: &[u8]) -> Option<Vec<Liquid>> {
    let [north, west] = floats_at(piece, 0x68)?;
    let first = u32_at(liquids, index * PIECE_ENTRY_BYTES)? as usize;
    let count = u32_at(liquids, index * PIECE_ENTRY_BYTES + 4)? as usize;
    (0..count)
        .map(|number| {
            let entry = liquids.get(first + number * GROUND_LIQUID_BYTES..)?;
            let [height] = floats_at(entry, 8)?;
            let [from_col, from_row, cols, rows] = *entry.get(12..)?.first_chunk()?;
            let shown_at = u32_at(entry, 16)? as usize;
            let is_shown = |square: usize| {
                Some(shown_at == 0 || liquids.get(shown_at + square / 8)? >> (square % 8) & 1 != 0)
            };
            let corner = |col: usize, row: usize| {
                [
                    north - (usize::from(from_row) + row) as f32 * SQUARE_YD,
                    west - (usize::from(from_col) + col) as f32 * SQUARE_YD,
                    height,
                ]
            };
            let mut squares = Vec::new();
            for row in 0..usize::from(rows) {
                for col in 0..usize::from(cols) {
                    if is_shown(row * usize::from(cols) + col)? {
                        squares.push([
                            corner(col, row),
                            corner(col + 1, row),
                            corner(col + 1, row + 1),
                            corner(col, row + 1),
                        ]);
                    }
                }
            }
            Some(Liquid {
                kind: u32::from(u16_at(entry, 0)?),
                squares,
            })
        })
        .collect()
}

/// The liquids by ID, from the `LiquidType` and `LiquidTypeXTexture` exports.
pub fn liquid_kinds(
    kinds_csv: &[u8],
    textures_csv: &[u8],
) -> Result<BTreeMap<u32, LiquidKind>, RaidMapError> {
    let first_textures: BTreeMap<u32, u32> =
        numbers(textures_csv, ["LiquidTypeID", "OrderIndex", "FileDataID"])
            .map_err(CsvReadError::into_table_error::<RaidMapError>)?
            .into_iter()
            .filter(|&[_, order, file]| order == 0 && file != 0)
            .map(|[kind, _, file]| (kind, file))
            .collect();
    Ok(signed(kinds_csv, ["ID", "MinimapStaticCol"])
        .map_err(CsvReadError::into_table_error::<RaidMapError>)?
        .into_iter()
        .filter_map(|[id, color]| {
            let id = u32::try_from(id).ok()?;
            let [blue, green, red, ..] = color.to_le_bytes();
            Some((
                id,
                LiquidKind {
                    texture: first_textures.get(&id).copied(),
                    color: [red, green, blue],
                },
            ))
        })
        .collect())
}
