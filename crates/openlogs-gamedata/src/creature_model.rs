//! The game's creature models (M2): the bones their corners hang on and how these move.

use std::collections::BTreeMap;

use crate::binary::{chunk, floats_at, numbers_u32, required, u16_at, u32_at};
use crate::prop_model::{PropModel, PropPart, VERTEX_BYTES, VERTICES_AT, array, prop_model};
use crate::raid_maps::RaidMapError;

/// Where a list stands: in the model, or in a chunk of the file that keeps the model's bones.
struct ListPlace {
    in_model: usize,
    chunk: &'static [u8; 4],
    in_chunk: usize,
}

const CLOCKS: ListPlace = ListPlace {
    in_model: 20,
    chunk: b"1SKS",
    in_chunk: 0,
};
const SEQUENCES: ListPlace = ListPlace {
    in_model: 28,
    chunk: b"1SKS",
    in_chunk: 8,
};
const BONES: ListPlace = ListPlace {
    in_model: 44,
    chunk: b"1BKS",
    in_chunk: 0,
};
const ATTACHMENTS: ListPlace = ListPlace {
    in_model: 240,
    chunk: b"1AKS",
    in_chunk: 0,
};
const SEQUENCE_BYTES: usize = 64;
const BONE_BYTES: usize = 88;
const ATTACHMENT_BYTES: usize = 40;
const LIST_BYTES: usize = 8;

const MOVES_AT: usize = 16;
const TURNS_AT: usize = 36;
const SCALES_AT: usize = 56;
const PIVOT_AT: usize = 76;

const IN_THIS_FILE: u32 = 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Movement {
    Stand,
    Walk,
    Run,
    Death,
}

impl Movement {
    const ALL: [Self; 4] = [Self::Stand, Self::Walk, Self::Run, Self::Death];

    fn number(self) -> u16 {
        match self {
            Self::Stand => 0,
            Self::Walk => 4,
            Self::Run => 5,
            Self::Death => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bone {
    pub parent: Option<u16>,
    /// The point the bone turns around, in yards from the model's origin.
    pub pivot: [f32; 3],
}

/// Values at times in milliseconds. A track without any rests.
#[derive(Debug, Clone, PartialEq)]
pub struct Track<const N: usize> {
    pub times: Vec<u32>,
    pub values: Vec<[f32; N]>,
}

impl<const N: usize> Track<N> {
    fn is_empty(&self) -> bool {
        self.times.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoneTracks {
    pub bone: u16,
    pub moves: Track<3>,
    /// Quaternions, the real part last.
    pub turns: Track<4>,
    pub scales: Track<3>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub movement: Movement,
    pub length_ms: u32,
    /// How fast the steps carry the model at its own size; 0 where the game does not say.
    pub yards_per_second: f32,
    pub bones: Vec<BoneTracks>,
}

/// What some bones do all the time, whatever the model's movement is.
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub length_ms: u32,
    pub bones: Vec<BoneTracks>,
}

/// Where worn things are fixed to the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attachment {
    pub bone: u16,
    pub place: [f32; 3],
}

/// A part of the body, with up to four bones and their shares (of 255) for each corner.
#[derive(Debug, Clone, PartialEq)]
pub struct CreaturePart {
    pub part: PropPart,
    pub bones: Vec<[u16; 4]>,
    pub weights: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreatureModel {
    body: PropModel,
    skeleton: Option<Vec<u8>>,
    bones: Vec<Bone>,
}

/// The file that keeps the model's bones and movements, if the model does not.
pub fn skeleton_file(m2: &[u8]) -> Result<Option<u32>, RaidMapError> {
    chunk(m2, b"DIKS")?
        .map(|file| u32_at(file, 0).ok_or(RaidMapError::Truncated))
        .transpose()
}

/// `skeleton` holds the [`skeleton_file`].
pub fn creature_model(m2: &[u8], skeleton: Option<Vec<u8>>) -> Result<CreatureModel, RaidMapError> {
    let mut model = CreatureModel {
        body: prop_model(m2)?,
        skeleton,
        bones: Vec::new(),
    };
    model.bones = model
        .list(&BONES, BONE_BYTES)?
        .chunks_exact(BONE_BYTES)
        .map(|bone| {
            let parent = u16_at(bone, 8).ok_or(RaidMapError::Truncated)?;
            Ok(Bone {
                parent: (parent != u16::MAX).then_some(parent),
                pivot: floats_at(bone, PIVOT_AT).ok_or(RaidMapError::Truncated)?,
            })
        })
        .collect::<Result<Vec<_>, RaidMapError>>()?;
    if model.bones.is_empty() {
        return Err(RaidMapError::BonesElsewhere);
    }
    Ok(model)
}

impl CreatureModel {
    /// The file that says which corners make up which part, for [`CreatureModel::parts`].
    pub fn skin(&self) -> u32 {
        self.body.skin
    }

    fn list(&self, place: &ListPlace, entry_bytes: usize) -> Result<&[u8], RaidMapError> {
        let (data, at) = self.source(place)?;
        array(data, at, entry_bytes)
    }

    /// The bytes that everything in the list counts its offsets in, and the list's place there.
    fn source(&self, place: &ListPlace) -> Result<(&[u8], usize), RaidMapError> {
        Ok(match &self.skeleton {
            None => (self.body.data(), place.in_model),
            Some(file) => (required(file, place.chunk)?, place.in_chunk),
        })
    }

    /// Parents stand before their children.
    pub fn bones(&self) -> &[Bone] {
        &self.bones
    }

    pub fn attachment(&self, point: u32) -> Option<Attachment> {
        let attachments = self.list(&ATTACHMENTS, ATTACHMENT_BYTES).ok()?;
        let found = attachments
            .chunks_exact(ATTACHMENT_BYTES)
            .find(|attachment| u32_at(attachment, 0) == Some(point))?;
        Some(Attachment {
            bone: u16_at(found, 4)?,
            place: floats_at(found, 8)?,
        })
    }

    /// The parts whose number `shows`; `textures` holds the files of the textures by their kind.
    pub fn parts(
        &self,
        skin: &[u8],
        textures: &BTreeMap<u32, u32>,
        shows: impl Fn(u16) -> bool,
    ) -> Result<Vec<CreaturePart>, RaidMapError> {
        let vertices = array(self.body.data(), VERTICES_AT, VERTEX_BYTES)?;
        let fours = |origins: &[u16], at: usize| -> Vec<[u8; 4]> {
            origins
                .iter()
                .map(|&vertex| {
                    let field = usize::from(vertex) * VERTEX_BYTES + at;
                    std::array::from_fn(|index| vertices[field + index])
                })
                .collect()
        };
        let parts = self.body.shown_parts(skin, textures, shows)?;
        Ok(parts
            .into_iter()
            .map(|(part, origins)| CreaturePart {
                part,
                weights: fours(&origins, 12),
                bones: fours(&origins, 16)
                    .into_iter()
                    .map(|bones| bones.map(u16::from))
                    .collect(),
            })
            .collect())
    }

    /// The movements the model has, without those of [`CreatureModel::loops`].
    pub fn clips(&self) -> Result<Vec<Clip>, RaidMapError> {
        let sequences = self.list(&SEQUENCES, SEQUENCE_BYTES)?;
        let mut clips = Vec::new();
        for movement in Movement::ALL {
            let found = sequences
                .chunks_exact(SEQUENCE_BYTES)
                .enumerate()
                .find(|(_, sequence)| {
                    u16_at(sequence, 0) == Some(movement.number()) && u16_at(sequence, 2) == Some(0)
                });
            let Some((index, sequence)) = found else {
                continue;
            };
            if u32_at(sequence, 12).is_none_or(|flags| flags & IN_THIS_FILE == 0) {
                return Err(RaidMapError::MovementElsewhere(movement));
            }
            let [yards_per_second] = floats_at(sequence, 8).ok_or(RaidMapError::Truncated)?;
            clips.push(Clip {
                movement,
                length_ms: u32_at(sequence, 4).ok_or(RaidMapError::Truncated)?,
                yards_per_second,
                bones: self.tracks(None, index)?,
            });
        }
        Ok(clips)
    }

    pub fn loops(&self) -> Result<Vec<Loop>, RaidMapError> {
        let clocks = numbers_u32(self.list(&CLOCKS, 4)?);
        let mut loops = Vec::new();
        for (clock, &length_ms) in (0u16..).zip(&clocks) {
            let bones = self.tracks(Some(clock), 0)?;
            if !bones.is_empty() {
                loops.push(Loop { length_ms, bones });
            }
        }
        Ok(loops)
    }

    /// What the bones do in the movement `index`, of the tracks that run on `clock`.
    fn tracks(&self, clock: Option<u16>, index: usize) -> Result<Vec<BoneTracks>, RaidMapError> {
        let mut tracks = Vec::new();
        let (data, at) = self.source(&BONES)?;
        let bones = array(data, at, BONE_BYTES)?.chunks_exact(BONE_BYTES);
        for (bone, entry) in (0u16..).zip(bones) {
            let read = BoneTracks {
                bone,
                moves: track(data, &entry[MOVES_AT..], clock, index, 12, floats_at)?,
                turns: track(data, &entry[TURNS_AT..], clock, index, 8, turn_at)?,
                scales: track(data, &entry[SCALES_AT..], clock, index, 12, floats_at)?,
            };
            if !(read.moves.is_empty() && read.turns.is_empty() && read.scales.is_empty()) {
                tracks.push(read);
            }
        }
        Ok(tracks)
    }
}

/// The track whose description starts `header`; its lists lie in `data`.
fn track<const N: usize>(
    data: &[u8],
    header: &[u8],
    clock: Option<u16>,
    index: usize,
    value_bytes: usize,
    value_at: fn(&[u8], usize) -> Option<[f32; N]>,
) -> Result<Track<N>, RaidMapError> {
    let mut track = Track {
        times: Vec::new(),
        values: Vec::new(),
    };
    if u16_at(header, 2) != Some(clock.unwrap_or(u16::MAX)) {
        return Ok(track);
    }
    let list = |field: usize, entry_bytes: usize| -> Result<&[u8], RaidMapError> {
        let lists = u32_at(header, field + 4).ok_or(RaidMapError::Truncated)? as usize;
        if u32_at(header, field).is_none_or(|count| index >= count as usize) {
            return Ok(&[]);
        }
        array(data, lists + index * LIST_BYTES, entry_bytes)
    };
    track.times = numbers_u32(list(4, 4)?);
    track.values = list(12, value_bytes)?
        .chunks_exact(value_bytes)
        .filter_map(|value| value_at(value, 0))
        .collect();
    if track.times.len() != track.values.len() {
        return Err(RaidMapError::Truncated);
    }
    Ok(track)
}

fn turn_at(bytes: &[u8], at: usize) -> Option<[f32; 4]> {
    let mut turn = [0.0; 4];
    for (index, part) in turn.iter_mut().enumerate() {
        let packed = i32::from(u16_at(bytes, at + index * 2)?.cast_signed());
        let half = i32::from(i16::MAX);
        let value = if packed < 0 {
            packed + half + 1
        } else {
            packed - half
        };
        *part = value as f32 / half as f32;
    }
    Some(turn)
}
