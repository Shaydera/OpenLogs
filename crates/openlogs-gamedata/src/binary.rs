//! The parts the game's binary files share: named chunks and little-endian fields.

use crate::raid_maps::RaidMapError;

const CHUNK_HEADER_BYTES: usize = 8;

/// A chunk's name and data; the file stores the names reversed.
pub(crate) type Chunk<'a> = ([u8; 4], &'a [u8]);

pub(crate) fn chunks(mut file: &[u8]) -> impl Iterator<Item = Result<Chunk<'_>, RaidMapError>> {
    std::iter::from_fn(move || {
        if file.is_empty() {
            return None;
        }
        let read = first_chunk(file);
        file = match &read {
            Ok((_, data)) => &file[CHUNK_HEADER_BYTES + data.len()..],
            Err(_) => &[],
        };
        Some(read)
    })
}

fn first_chunk(file: &[u8]) -> Result<Chunk<'_>, RaidMapError> {
    let (header, after) = file
        .split_at_checked(CHUNK_HEADER_BYTES)
        .ok_or(RaidMapError::Truncated)?;
    let length = u32_at(header, 4).ok_or(RaidMapError::Truncated)? as usize;
    let data = after.get(..length).ok_or(RaidMapError::Truncated)?;
    Ok(([header[3], header[2], header[1], header[0]], data))
}

/// The data of the first chunk `name`.
pub(crate) fn chunk<'a>(file: &'a [u8], name: &[u8; 4]) -> Result<Option<&'a [u8]>, RaidMapError> {
    for chunk in chunks(file) {
        let (found, data) = chunk?;
        if found == *name {
            return Ok(Some(data));
        }
    }
    Ok(None)
}

/// The data of the first chunk `name`, empty without one.
pub(crate) fn optional<'a>(file: &'a [u8], name: &[u8; 4]) -> Result<&'a [u8], RaidMapError> {
    Ok(chunk(file, name)?.unwrap_or_default())
}

pub(crate) fn required<'a>(
    file: &'a [u8],
    name: &'static [u8; 4],
) -> Result<&'a [u8], RaidMapError> {
    chunk(file, name)?
        .ok_or_else(|| RaidMapError::MissingChunk(String::from_utf8_lossy(name).into_owned()))
}

pub(crate) fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let field = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes(field.try_into().ok()?))
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}

pub(crate) fn floats_at<const N: usize>(bytes: &[u8], at: usize) -> Option<[f32; N]> {
    let mut floats = [0.0; N];
    for (index, float) in floats.iter_mut().enumerate() {
        *float = f32::from_bits(u32_at(bytes, at + index * 4)?);
    }
    Some(floats)
}

pub(crate) fn vectors<const N: usize>(data: &[u8]) -> Vec<[f32; N]> {
    data.chunks_exact(N * 4)
        .filter_map(|entry| floats_at(entry, 0))
        .collect()
}

pub(crate) fn numbers_u32(data: &[u8]) -> Vec<u32> {
    data.chunks_exact(4)
        .filter_map(|entry| u32_at(entry, 0))
        .collect()
}
