//! The files the 3D view loads: meshes behind a header that says where their parts are.

use std::array;
use std::collections::BTreeSet;
use std::io::{self, Write};

use flate2::Compression;
use flate2::write::GzEncoder;
use openlogs_gamedata::{Look, Place, shares};
use serde::Serialize;

#[derive(Clone)]
pub struct Mesh {
    pub textures: Vec<u32>,
    pub mix: MeshMix,
    pub look: Look,
    pub two_sided: bool,
    pub strength: f32,
    pub places: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<Vec<[f32; 2]>>,
    pub colors: Vec<[u8; 4]>,
    pub weights: Option<Vec<[u8; 4]>>,
    pub weight_map: Option<Vec<[u8; 4]>>,
    pub triangles: Vec<[u32; 3]>,
    pub instances: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MeshMix {
    Single,
    Overlay,
    /// Up to four textures, as strong as each corner says.
    Weights,
    /// Up to four textures, as strong as the mesh's weight map says.
    Ground,
}

/// Triangles and where they are. As in [`MeshHeader`], every part starts in the data at a
/// multiple of 4 bytes.
#[derive(Serialize)]
pub struct ShapeHeader {
    vertices: usize,
    /// Four `u16`, the last one unused: steps of `size` / 65535 from `origin`.
    position: usize,
    origin: [f32; 3],
    size: f32,
    /// `u32` if `wide`, else `u16`.
    indices: usize,
    count: usize,
    wide: bool,
}

/// Where the parts of a mesh start in the data, in bytes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshHeader {
    #[serde(flatten)]
    shape: ShapeHeader,
    /// Four `i8`, the last one unused.
    normal: usize,
    /// Two `f32` for each texture. The ground's textures share one, which runs from 0 to
    /// [`openlogs_gamedata::GROUND_REPEATS`] across the weight map.
    uvs: Vec<usize>,
    /// Red, green and blue, 127 for a texture shown as it is, and how much of an `overlay`'s
    /// first texture covers the second; four `u8`, as are `weights`.
    color: usize,
    weights: Option<usize>,
    /// 64 rows of 64 times four `u8`.
    weight_map: Option<usize>,
    /// `null` for a layer without a texture, or with one that could not be exported.
    textures: Vec<Option<u32>>,
    mix: MeshMix,
    look: &'static str,
    two_sided: bool,
    /// 0 to 1: how much of a `blend` or `glow` shows.
    strength: f32,
    /// Twelve `f32` each: the rows of a 3 × 4 matrix.
    instances: Option<usize>,
    instance_count: usize,
}

pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bounds {
    pub fn of<'a>(places: impl IntoIterator<Item = &'a [f32; 3]>) -> Self {
        let mut bounds = Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        };
        for place in places {
            bounds.min = array::from_fn(|axis| bounds.min[axis].min(place[axis]));
            bounds.max = array::from_fn(|axis| bounds.max[axis].max(place[axis]));
        }
        bounds
    }

    pub fn longest(&self) -> f32 {
        (0..3)
            .map(|axis| self.max[axis] - self.min[axis])
            .fold(0.0, f32::max)
    }
}

#[derive(Default)]
pub struct Data(Vec<u8>);

impl Data {
    pub fn add(&mut self, mesh: &Mesh, missing: &BTreeSet<u32>) -> MeshHeader {
        let textures: Vec<Option<u32>> = mesh
            .textures
            .iter()
            .map(|texture| (*texture != 0 && !missing.contains(texture)).then_some(*texture))
            .collect();
        let shown = array::from_fn(|layer| textures.get(layer).is_some_and(Option::is_some));
        let shared_out = |weights: &Vec<[u8; 4]>| -> Vec<u8> {
            let shared = weights.iter().map(|&weights| shares(weights, shown));
            shared.flatten().collect()
        };
        MeshHeader {
            shape: self.add_shape(&mesh.places, &mesh.triangles),
            normal: self.put(
                mesh.normals
                    .iter()
                    .flat_map(|normal| packed_normal(*normal)),
            ),
            uvs: mesh
                .uvs
                .iter()
                .map(|uvs| {
                    self.put(
                        uvs.as_flattened()
                            .iter()
                            .flat_map(|part| part.to_le_bytes()),
                    )
                })
                .collect(),
            color: self.put(mesh.colors.iter().copied().flatten()),
            weights: mesh
                .weights
                .as_ref()
                .map(|weights| self.put(shared_out(weights))),
            weight_map: mesh
                .weight_map
                .as_ref()
                .map(|weights| self.put(shared_out(weights))),
            textures,
            mix: mesh.mix,
            look: look_name(mesh.look),
            two_sided: mesh.two_sided,
            strength: mesh.strength,
            instances: mesh.instances.as_ref().map(|places| {
                self.put(
                    places
                        .iter()
                        .flat_map(|place| place.0.as_flattened())
                        .flat_map(|part| part.to_le_bytes()),
                )
            }),
            instance_count: mesh.instances.as_ref().map_or(0, Vec::len),
        }
    }

    pub fn add_shape(&mut self, places: &[[f32; 3]], triangles: &[[u32; 3]]) -> ShapeHeader {
        let bounds = Bounds::of(places);
        let size = bounds.longest().max(f32::EPSILON);
        let steps = |place: &[f32; 3]| -> [u16; 4] {
            array::from_fn(|axis| match axis {
                3 => 0,
                _ => ((place[axis] - bounds.min[axis]) / size * f32::from(u16::MAX)).round() as u16,
            })
        };
        let wide = places.len() >= usize::from(u16::MAX);
        let corners = triangles.as_flattened();
        ShapeHeader {
            vertices: places.len(),
            position: self.put(places.iter().flat_map(steps).flat_map(u16::to_le_bytes)),
            origin: bounds.min,
            size,
            indices: if wide {
                self.put(corners.iter().flat_map(|corner| corner.to_le_bytes()))
            } else {
                self.put(
                    corners
                        .iter()
                        .flat_map(|&corner| (corner as u16).to_le_bytes()),
                )
            },
            count: corners.len(),
            wide,
        }
    }

    /// Adds `bytes` and returns where they start.
    pub fn put(&mut self, bytes: impl IntoIterator<Item = u8>) -> usize {
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        let start = self.0.len();
        self.0.extend(bytes);
        start
    }
}

fn packed_normal(normal: [f32; 3]) -> [u8; 4] {
    let length = normal.iter().map(|part| part * part).sum::<f32>().sqrt();
    array::from_fn(|axis| match normal.get(axis) {
        Some(part) if length > 0.0 => {
            ((part / length * f32::from(i8::MAX)).round() as i8).cast_unsigned()
        }
        _ => 0,
    })
}

fn look_name(look: Look) -> &'static str {
    match look {
        Look::Solid => "solid",
        Look::CutOut => "cutOut",
        Look::Blend => "blend",
        Look::Glow => "glow",
        Look::Liquid => "liquid",
    }
}

/// The compressed file: the length of the header as a `u32`, the header as JSON filled up with
/// spaces to a multiple of 4, and the data its offsets count into. All little-endian.
pub fn packed(header: &impl Serialize, data: &Data) -> io::Result<Vec<u8>> {
    let mut header = serde_json::to_vec(header)?;
    header.resize(header.len().next_multiple_of(4), b' ');

    let mut file = GzEncoder::new(Vec::new(), Compression::best());
    file.write_all(&(header.len() as u32).to_le_bytes())?;
    file.write_all(&header)?;
    file.write_all(&data.0)?;
    file.finish()
}

#[cfg(test)]
pub mod testing {
    use std::io::Read;

    use flate2::read::GzDecoder;
    use serde_json::Value;

    /// The header of a packed file and the data behind it.
    pub fn unpacked(file: &[u8]) -> (Value, Vec<u8>) {
        let mut bytes = Vec::new();
        GzDecoder::new(file).read_to_end(&mut bytes).unwrap();
        let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let header = serde_json::from_slice(&bytes[4..4 + length]).unwrap();
        assert_eq!(length % 4, 0);
        (header, bytes.split_off(4 + length))
    }
}
