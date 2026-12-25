//! A figure for the 3D view in one file: a [`crate::mesh_file`] whose corners hang on bones, with the
//! bones and how they move. Places are in yards of the model: x where it looks, z up.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use openlogs_gamedata::{
    Attachment, Bone, BoneTracks, Clip, CreaturePart, Look, Loop, Movement, PLAIN, PropPart, Track,
    shares,
};
use serde::Serialize;

use crate::mesh_file::{Data, Mesh, MeshHeader, MeshMix, packed};

/// Corners name their bones by a byte.
const MAX_BONES: usize = 256;

pub struct Figure {
    pub parts: Vec<CreaturePart>,
    pub bones: Vec<Bone>,
    pub clips: Vec<Clip>,
    pub loops: Vec<Loop>,
}

#[derive(Serialize)]
struct Header {
    meshes: Vec<FigureMeshHeader>,
    /// Parents stand before their children.
    skeleton: Vec<BoneHeader>,
    clips: Vec<ClipHeader>,
    /// What goes on beside every clip, again and again.
    loops: Vec<LoopHeader>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FigureMeshHeader {
    #[serde(flatten)]
    mesh: MeshHeader,
    /// Four `u8` for each corner: indices into the skeleton.
    bones: usize,
    /// Four `u8` for each corner, which add up to 255.
    bone_shares: usize,
}

#[derive(Serialize)]
struct BoneHeader {
    parent: Option<usize>,
    pivot: [f32; 3],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipHeader {
    movement: &'static str,
    length_ms: u32,
    yards_per_second: f32,
    tracks: Vec<TrackHeader>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoopHeader {
    length_ms: u32,
    tracks: Vec<TrackHeader>,
}

#[derive(Serialize)]
struct TrackHeader {
    bone: usize,
    kind: &'static str,
    keys: usize,
    /// Milliseconds, `u16`.
    times: usize,
    /// For a `turn` four `i16`, a quaternion in steps of 1 / 32767 with the real part last; for a
    /// `move` or `scale` three `f32`.
    values: usize,
}

impl Figure {
    /// Fixes a model of its own to the body.
    pub fn wear(&mut self, at: Attachment, parts: Vec<PropPart>) {
        for mut part in parts {
            for place in &mut part.places {
                *place = std::array::from_fn(|axis| place[axis] + at.place[axis]);
            }
            self.parts.push(CreaturePart {
                bones: vec![[at.bone, 0, 0, 0]; part.places.len()],
                weights: vec![[u8::MAX, 0, 0, 0]; part.places.len()],
                part,
            });
        }
    }

    /// The textures in use, and whether their transparency shows.
    pub fn textures(&self) -> BTreeMap<u32, bool> {
        let mut textures = BTreeMap::new();
        for CreaturePart { part, .. } in &self.parts {
            *textures.entry(part.texture).or_default() |= part.look != Look::Solid;
        }
        textures
    }

    pub fn finish(&self) -> io::Result<Vec<u8>> {
        let kept = self.carrying_bones();
        if kept.len() > MAX_BONES {
            return Err(io::Error::other(format!("{} bones carry it", kept.len())));
        }
        let mut data = Data::default();
        let header = Header {
            meshes: self
                .parts
                .iter()
                .map(|part| add_part(&mut data, part, &kept))
                .collect(),
            skeleton: kept
                .keys()
                .map(|&bone| {
                    let Bone { parent, pivot } = self.bones[usize::from(bone)];
                    BoneHeader {
                        parent: parent.map(|parent| kept[&parent]),
                        pivot,
                    }
                })
                .collect(),
            clips: self
                .clips
                .iter()
                .map(|clip| ClipHeader {
                    movement: movement_name(clip.movement),
                    length_ms: clip.length_ms,
                    yards_per_second: clip.yards_per_second,
                    tracks: add_tracks(&mut data, &clip.bones, &kept, false),
                })
                .collect(),
            loops: self
                .loops
                .iter()
                .map(|cycle| {
                    let rests = !(1..=u32::from(u16::MAX)).contains(&cycle.length_ms);
                    LoopHeader {
                        length_ms: if rests { 1 } else { cycle.length_ms },
                        tracks: add_tracks(&mut data, &cycle.bones, &kept, rests),
                    }
                })
                .collect(),
        };
        packed(&header, &data)
    }

    /// The bones that corners hang on and all their parents, each with its place in the file.
    fn carrying_bones(&self) -> BTreeMap<u16, usize> {
        let mut carrying = BTreeSet::new();
        for part in &self.parts {
            for (bones, weights) in part.bones.iter().zip(&part.weights) {
                for (&bone, _) in bones.iter().zip(weights).filter(|(_, weight)| **weight > 0) {
                    let mut next = Some(bone);
                    while let Some(bone) = next.filter(|bone| carrying.insert(*bone)) {
                        next = self.bones[usize::from(bone)].parent;
                    }
                }
            }
        }
        carrying.into_iter().zip(0..).collect()
    }
}

fn add_part(data: &mut Data, part: &CreaturePart, kept: &BTreeMap<u16, usize>) -> FigureMeshHeader {
    let CreaturePart {
        part,
        bones,
        weights,
    } = part;
    let mesh = Mesh {
        textures: vec![part.texture],
        mix: MeshMix::Single,
        look: part.look,
        two_sided: part.two_sided,
        strength: part.strength,
        places: part.places.clone(),
        normals: part.normals.clone(),
        uvs: vec![part.uvs.clone()],
        colors: vec![PLAIN; part.places.len()],
        weights: None,
        weight_map: None,
        triangles: part.triangles.clone(),
        instances: None,
    };
    let in_file = |bone: &u16| kept.get(bone).map_or(0, |&bone| bone as u8);
    FigureMeshHeader {
        mesh: data.add(&mesh, &BTreeSet::new()),
        bones: data.put(bones.as_flattened().iter().map(in_file)),
        bone_shares: data.put(
            weights
                .iter()
                .flat_map(|&weights| shares(weights, [true; 4])),
        ),
    }
}

/// Adds the tracks of the `kept` bones, only their first key each if they rest.
fn add_tracks(
    data: &mut Data,
    bones: &[BoneTracks],
    kept: &BTreeMap<u16, usize>,
    rests: bool,
) -> Vec<TrackHeader> {
    let mut tracks = Vec::new();
    for bone in bones {
        let Some(&index) = kept.get(&bone.bone) else {
            continue;
        };
        let turn_bytes = |turn: &[f32; 4]| -> Vec<u8> {
            turn.iter()
                .flat_map(|part| ((part * f32::from(i16::MAX)).round() as i16).to_le_bytes())
                .collect()
        };
        tracks.extend([
            add_track(data, index, "move", &bone.moves, rests, float_bytes),
            add_track(data, index, "turn", &bone.turns, rests, turn_bytes),
            add_track(data, index, "scale", &bone.scales, rests, float_bytes),
        ]);
    }
    tracks.into_iter().flatten().collect()
}

fn float_bytes(floats: &[f32; 3]) -> Vec<u8> {
    floats.iter().flat_map(|part| part.to_le_bytes()).collect()
}

fn add_track<const N: usize>(
    data: &mut Data,
    bone: usize,
    kind: &'static str,
    track: &Track<N>,
    rests: bool,
    value_bytes: impl Fn(&[f32; N]) -> Vec<u8>,
) -> Option<TrackHeader> {
    let values = &track.values;
    let last = if rests {
        0
    } else {
        values.len().checked_sub(1)?
    };
    let is_needed = |at: usize| {
        at == 0 || at == last || values[at] != values[at - 1] || values[at] != values[at + 1]
    };
    let keys: Vec<usize> = (0..values.len().min(last + 1))
        .filter(|&at| is_needed(at))
        .collect();
    (!keys.is_empty()).then(|| TrackHeader {
        bone,
        kind,
        keys: keys.len(),
        times: data.put(
            keys.iter()
                .flat_map(|&key| (track.times[key] as u16).to_le_bytes()),
        ),
        values: data.put(keys.iter().flat_map(|&key| value_bytes(&values[key]))),
    })
}

fn movement_name(movement: Movement) -> &'static str {
    match movement {
        Movement::Stand => "stand",
        Movement::Walk => "walk",
        Movement::Run => "run",
        Movement::Death => "death",
    }
}

#[cfg(test)]
mod tests {
    use openlogs_gamedata::{Look, Movement, PropPart};
    use serde_json::{Value, json};

    use super::*;
    use crate::mesh_file::testing::unpacked;

    const TEXTURE: u32 = 8;

    fn triangle() -> PropPart {
        PropPart {
            texture: TEXTURE,
            look: Look::CutOut,
            two_sided: false,
            strength: 1.0,
            places: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            triangles: vec![[0, 1, 2]],
        }
    }

    /// The part hangs on bone 3, whose parent is bone 1; bones 0 and 2 carry nothing.
    fn body() -> CreaturePart {
        CreaturePart {
            part: triangle(),
            bones: vec![[3, 0, 0, 0]; 3],
            weights: vec![[255, 0, 0, 0]; 3],
        }
    }

    fn bones() -> Vec<Bone> {
        [None, None, Some(0), Some(1)]
            .into_iter()
            .zip([0.0f32, 1.0, 2.0, 3.0])
            .map(|(parent, height)| Bone {
                parent,
                pivot: [0.0, 0.0, height],
            })
            .collect()
    }

    fn turning(bone: u16) -> BoneTracks {
        let rest = [0.0, 0.0, 0.0, 1.0];
        BoneTracks {
            bone,
            moves: Track {
                times: vec![],
                values: vec![],
            },
            turns: Track {
                times: vec![0, 100, 200, 900],
                values: vec![rest, rest, rest, [0.0, 0.0, 1.0, 0.0]],
            },
            scales: Track {
                times: vec![],
                values: vec![],
            },
        }
    }

    fn figure() -> Figure {
        Figure {
            parts: vec![body()],
            bones: bones(),
            clips: vec![Clip {
                movement: Movement::Walk,
                length_ms: 1000,
                yards_per_second: 2.5,
                bones: vec![turning(2), turning(3)],
            }],
            loops: vec![],
        }
    }

    fn numbers<const N: usize>(data: &[u8], at: &Value, count: usize) -> Vec<[u8; N]> {
        let at = at.as_u64().unwrap() as usize;
        data[at..at + count * N].as_chunks().0.to_vec()
    }

    #[test]
    fn a_figure_file_can_be_read_back() {
        let (header, data) = unpacked(&figure().finish().unwrap());

        let mesh = &header["meshes"][0];
        assert_eq!(mesh["textures"], json!([TEXTURE]));
        assert_eq!(
            header["skeleton"],
            json!([{ "parent": null, "pivot": [0.0, 0.0, 1.0] }, { "parent": 0, "pivot": [0.0, 0.0, 3.0] }]),
            "bones that carry nothing are left out"
        );
        assert_eq!(numbers::<4>(&data, &mesh["bones"], 3), [[1, 0, 0, 0]; 3]);
        assert_eq!(
            numbers::<4>(&data, &mesh["boneShares"], 3),
            [[255, 0, 0, 0]; 3]
        );
        let clip = &header["clips"][0];
        assert_eq!(
            (
                &clip["movement"],
                &clip["lengthMs"],
                &clip["yardsPerSecond"]
            ),
            (&json!("walk"), &json!(1000), &json!(2.5))
        );
        let [turn] = &clip["tracks"].as_array().unwrap()[..] else {
            panic!("{clip}");
        };
        assert_eq!((&turn["bone"], &turn["kind"]), (&json!(1), &json!("turn")));
        assert_eq!(
            numbers::<2>(&data, &turn["times"], 3)
                .into_iter()
                .map(u16::from_le_bytes)
                .collect::<Vec<_>>(),
            [0, 200, 900],
            "a key that repeats both neighbours is left out"
        );
        assert_eq!(
            numbers::<8>(&data, &turn["values"], 3)[2],
            [0, 0, 0, 0, 0xff, 0x7f, 0, 0]
        );
    }

    #[test]
    fn a_worn_item_follows_its_bone() {
        let mut figure = figure();
        figure.bones.resize(
            301,
            Bone {
                parent: None,
                pivot: [0.0, 0.0, 9.0],
            },
        );
        let shoulder = Attachment {
            bone: 300,
            place: [0.0, 5.0, 0.0],
        };

        figure.wear(shoulder, vec![triangle()]);

        let (header, data) = unpacked(&figure.finish().unwrap());
        let worn = &header["meshes"][1];
        assert_eq!(worn["origin"], json!([0.0, 5.0, 0.0]));
        let bone = usize::from(numbers::<4>(&data, &worn["bones"], 1)[0][0]);
        assert_eq!(header["skeleton"][bone]["pivot"], json!([0.0, 0.0, 9.0]));
    }
}
