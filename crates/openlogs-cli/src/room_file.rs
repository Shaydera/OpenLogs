//! A boss room for the 3D view in one file. Unzipped (gzip), it is, all little-endian:
//!
//! 1. the length of the header in bytes, a `u32`
//! 2. the header: JSON that lists the meshes, filled up with spaces to a multiple of 4
//! 3. the meshes' data; the header's offsets count from its start
//!
//! Places are in yards from the room's centre and floor: x north, y west, z up. A `liquid`
//! without a texture has its corners' colour.

use std::array;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};

use flate2::Compression;
use flate2::write::GzEncoder;
use openlogs_gamedata::{
    Corner, Ground, LiquidKind, Look, Material, Mix, PLAIN, Place, PropPart, Triangle, shares,
};
use serde::Serialize;

/// Yards below and above the floor that belong to the room.
const BELOW: f32 = 60.0;
const ABOVE: f32 = 90.0;
const LIQUID_REPEAT_YD: f32 = 25.0;

pub struct RoomBuilder {
    origin: [f32; 3],
    radius: f32,
    surfaces: BTreeMap<SurfaceKind, Surface>,
    grounds: Vec<Mesh>,
    props: Vec<Prop>,
}

/// Triangles that look alike share a mesh.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SurfaceKind {
    textures: Vec<u32>,
    mix: Mix,
    look: Look,
    two_sided: bool,
}

#[derive(Default)]
struct Surface {
    corners: Vec<Corner>,
    /// Index of each corner already in `corners`, by its bits.
    known: HashMap<Vec<u32>, u32>,
    triangles: Vec<[u32; 3]>,
}

struct Prop {
    mesh: Mesh,
    /// Longest side of the whole model the mesh belongs to, before each instance's scale.
    model_yd: f32,
}

#[derive(Clone)]
struct Mesh {
    textures: Vec<u32>,
    mix: MeshMix,
    look: Look,
    two_sided: bool,
    strength: f32,
    places: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<Vec<[f32; 2]>>,
    colors: Vec<[u8; 4]>,
    weights: Option<Vec<[u8; 4]>>,
    weight_map: Option<Vec<[u8; 4]>>,
    triangles: Vec<[u32; 3]>,
    instances: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum MeshMix {
    Single,
    Overlay,
    /// Up to four textures, as strong as each corner says.
    Weights,
    /// Up to four textures, as strong as the mesh's weight map says.
    Ground,
}

#[derive(Serialize)]
struct Header {
    meshes: Vec<MeshHeader>,
}

/// Where the parts of a mesh start in the data, in bytes; every start is a multiple of 4.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeshHeader {
    vertices: usize,
    /// Four `u16`, the last one unused: steps of `size` / 65535 from `origin`.
    position: usize,
    origin: [f32; 3],
    size: f32,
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
    /// `u32` if `wide`, else `u16`.
    indices: usize,
    count: usize,
    wide: bool,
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

/// The corners without the texture places of layers that show nowhere between them, so that these
/// need no space and do not keep corners apart.
fn without_unseen_layers(corners: [Corner; 3], material: &Material) -> [Corner; 3] {
    let has_texture =
        array::from_fn(|layer| material.layers.get(layer).is_some_and(|&file| file != 0));
    let corners = corners.map(|corner| Corner {
        weights: match material.mix {
            Mix::Weights => shares(corner.weights, has_texture),
            _ => [0; 4],
        },
        ..corner
    });
    let is_seen = |layer: usize| match material.mix {
        Mix::Weights => corners.iter().any(|corner| corner.weights[layer] > 0),
        _ => layer < material.layers.len(),
    };
    corners.map(|corner| Corner {
        uvs: array::from_fn(|layer| {
            if is_seen(layer) {
                corner.uvs[layer]
            } else {
                [0.0; 2]
            }
        }),
        ..corner
    })
}

impl RoomBuilder {
    /// A room around `centre`, in log coordinates, `radius` yards to each side.
    pub fn new([north, west]: [f32; 2], floor: f32, radius: f32) -> Self {
        Self {
            origin: [north, west, floor],
            radius,
            surfaces: BTreeMap::new(),
            grounds: Vec::new(),
            props: Vec::new(),
        }
    }

    /// Adds those of a building's triangles, in log coordinates, that lie in the room.
    pub fn add_triangles(&mut self, triangles: &[Triangle], materials: &[Material]) {
        for triangle in triangles {
            let Some(material) = materials.get(triangle.material) else {
                continue;
            };
            let corners = triangle.corners.map(|corner| Corner {
                at: self.seen_from_centre(corner.at),
                ..corner
            });
            let corners = without_unseen_layers(corners, material);
            let kind = SurfaceKind {
                textures: material.layers.clone(),
                mix: material.mix,
                look: material.look,
                two_sided: material.two_sided,
            };
            self.add_surface(corners, &kind);
        }
    }

    /// Adds the part of a triangle that lies in the room.
    fn add_surface(&mut self, corners: [Corner; 3], kind: &SurfaceKind) {
        if !is_in_reach(corners.map(|corner| corner.at)) {
            return;
        }
        let edges = [(0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)];
        let inside = edges
            .into_iter()
            .fold(corners.to_vec(), |shape, (axis, side)| {
                cut(&shape, |corner| self.radius - side * corner.at[axis])
            });
        let Some((&first, rest)) = inside.split_first() else {
            return;
        };
        for pair in rest.windows(2) {
            self.surfaces
                .entry(kind.clone())
                .or_default()
                .add([first, pair[0], pair[1]]);
        }
    }

    /// Adds those of a liquid's `squares`, in log coordinates, that lie in the room.
    pub fn add_liquid(&mut self, squares: &[[[f32; 3]; 4]], liquid: &LiquidKind) {
        let [red, green, blue] = liquid.color;
        let kind = SurfaceKind {
            textures: vec![liquid.texture.unwrap_or_default()],
            mix: Mix::Single,
            look: Look::Liquid,
            two_sided: true,
        };
        for square in squares {
            let [a, b, c, d] = square.map(|at| self.seen_from_centre(at)).map(|at| Corner {
                at,
                normal: [0.0, 0.0, 1.0],
                uvs: [[at[0], at[1]].map(|yards| yards / LIQUID_REPEAT_YD); 4],
                color: [red, green, blue, u8::MAX],
                weights: [0; 4],
            });
            for corners in [[a, b, c], [a, c, d]] {
                self.add_surface(corners, &kind);
            }
        }
    }

    pub fn add_ground(&mut self, ground: &Ground) {
        let places: Vec<[f32; 3]> = ground
            .corners
            .iter()
            .map(|corner| self.seen_from_centre(corner.at))
            .collect();
        let triangles: Vec<[u32; 3]> = ground
            .triangles
            .iter()
            .filter(|triangle| self.holds(triangle.map(|corner| places[corner as usize])))
            .copied()
            .collect();
        if triangles.is_empty() {
            return;
        }
        self.grounds.push(Mesh {
            textures: ground.layers.clone(),
            mix: MeshMix::Ground,
            look: Look::Solid,
            two_sided: false,
            strength: 1.0,
            places,
            normals: ground.corners.iter().map(|corner| corner.normal).collect(),
            uvs: vec![ground.corners.iter().map(|corner| corner.uvs[0]).collect()],
            colors: ground.corners.iter().map(|corner| corner.color).collect(),
            weights: None,
            weight_map: Some(ground.weights.clone()),
            triangles,
            instances: None,
        });
    }

    /// Adds the model made of `parts` at those of its `places`, in log coordinates, that lie in
    /// the room.
    pub fn add_props(&mut self, parts: &[PropPart], places: &[Place]) {
        let instances: Vec<Place> = places
            .iter()
            .map(|place| Place::moved(self.origin.map(|part| -part)).of(place))
            .filter(|place| self.holds([place.position(); 3]))
            .collect();
        if instances.is_empty() {
            return;
        }
        let model_yd = Bounds::of(parts.iter().flat_map(|part| &part.places)).longest();
        for part in parts.iter().filter(|part| !part.triangles.is_empty()) {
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
                instances: Some(instances.clone()),
            };
            self.props.push(Prop { mesh, model_yd });
        }
    }

    /// Adds a model that units stand on: the app takes their heights from the room's surfaces, not
    /// from its props.
    pub fn add_floor_prop(&mut self, parts: &[PropPart], place: &Place) {
        for part in parts {
            let material = Material {
                layers: vec![part.texture],
                mix: Mix::Single,
                look: part.look,
                two_sided: part.two_sided,
            };
            let corner = |index: u32| {
                let index = index as usize;
                Corner {
                    at: part.places[index],
                    normal: part.normals[index],
                    uvs: [part.uvs[index]; 4],
                    color: PLAIN,
                    weights: [0; 4],
                }
            };
            let triangles: Vec<Triangle> = part
                .triangles
                .iter()
                .map(|corners| Triangle {
                    corners: corners.map(corner),
                    material: 0,
                })
                .map(|triangle| triangle.placed(place))
                .collect();
            self.add_triangles(&triangles, &[material]);
        }
    }

    pub fn drop_small_props(&mut self, yards: f32) {
        for prop in &mut self.props {
            if let Some(instances) = &mut prop.mesh.instances {
                instances.retain(|place| prop.model_yd * scale(place) >= yards);
            }
        }
        self.props.retain(|prop| {
            prop.mesh
                .instances
                .as_ref()
                .is_some_and(|all| !all.is_empty())
        });
    }

    /// The textures in use, and whether their transparency shows.
    pub fn textures(&self) -> BTreeMap<u32, bool> {
        let mut textures = BTreeMap::new();
        for mesh in self.meshes() {
            for (layer, &texture) in mesh.textures.iter().enumerate() {
                let shows = match layer {
                    0 => !matches!(mesh.look, Look::Solid | Look::Liquid),
                    1 => mesh.mix == MeshMix::Overlay,
                    _ => false,
                };
                if texture != 0 {
                    *textures.entry(texture).or_default() |= shows;
                }
            }
        }
        textures
    }

    /// The compressed file; textures in `missing` are left open.
    pub fn finish(&self, missing: &BTreeSet<u32>) -> io::Result<Vec<u8>> {
        let mut data = Data::default();
        let meshes = self
            .meshes()
            .iter()
            .map(|mesh| data.add(mesh, missing))
            .collect();
        let mut header = serde_json::to_vec(&Header { meshes })?;
        header.resize(header.len().next_multiple_of(4), b' ');

        let mut file = GzEncoder::new(Vec::new(), Compression::best());
        file.write_all(&(header.len() as u32).to_le_bytes())?;
        file.write_all(&header)?;
        file.write_all(&data.0)?;
        file.finish()
    }

    fn meshes(&self) -> Vec<Cow<'_, Mesh>> {
        let surfaces = self
            .surfaces
            .iter()
            .map(|(kind, surface)| Cow::Owned(surface.mesh(kind)));
        let grounds = self.grounds.iter().map(Cow::Borrowed);
        let props = self.props.iter().map(|prop| Cow::Borrowed(&prop.mesh));
        surfaces.chain(grounds).chain(props).collect()
    }

    /// Whether a box, in log coordinates, reaches into the room.
    pub fn reaches(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        let (min, max) = (self.seen_from_centre(min), self.seen_from_centre(max));
        let below = [-self.radius, -self.radius, -BELOW];
        let above = [self.radius, self.radius, ABOVE];
        (0..3).all(|axis| min[axis] <= above[axis] && max[axis] >= below[axis])
    }

    fn seen_from_centre(&self, at: [f32; 3]) -> [f32; 3] {
        array::from_fn(|axis| at[axis] - self.origin[axis])
    }

    fn holds(&self, corners: [[f32; 3]; 3]) -> bool {
        let middle = |axis: usize| corners.iter().map(|corner| corner[axis]).sum::<f32>() / 3.0;
        middle(0).abs() <= self.radius && middle(1).abs() <= self.radius && is_in_reach(corners)
    }
}

/// Whether a triangle is neither too far below the floor nor too far above it.
fn is_in_reach(corners: [[f32; 3]; 3]) -> bool {
    let bounds = Bounds::of(&corners);
    bounds.max[2] >= -BELOW && bounds.min[2] <= ABOVE
}

/// The part of a shape on the side of an edge where `distance` is not negative.
fn cut(shape: &[Corner], distance: impl Fn(&Corner) -> f32) -> Vec<Corner> {
    let mut kept = Vec::with_capacity(shape.len() + 1);
    for (index, corner) in shape.iter().enumerate() {
        let next = &shape[(index + 1) % shape.len()];
        let (here, there) = (distance(corner), distance(next));
        if here >= 0.0 {
            kept.push(*corner);
        }
        if here * there < 0.0 {
            kept.push(between(corner, next, here / (here - there)));
        }
    }
    kept
}

fn between(from: &Corner, to: &Corner, share: f32) -> Corner {
    let mix = |a: f32, b: f32| a + (b - a) * share;
    let bytes = |a: [u8; 4], b: [u8; 4]| {
        array::from_fn(|part| mix(f32::from(a[part]), f32::from(b[part])).round() as u8)
    };
    Corner {
        at: array::from_fn(|axis| mix(from.at[axis], to.at[axis])),
        normal: array::from_fn(|axis| mix(from.normal[axis], to.normal[axis])),
        uvs: array::from_fn(|set| array::from_fn(|at| mix(from.uvs[set][at], to.uvs[set][at]))),
        color: bytes(from.color, to.color),
        weights: bytes(from.weights, to.weights),
    }
}

impl Surface {
    fn add(&mut self, corners: [Corner; 3]) {
        self.triangles.push(corners.map(|corner| {
            let next = self.corners.len() as u32;
            let index = *self.known.entry(bits(&corner)).or_insert(next);
            if index == next {
                self.corners.push(corner);
            }
            index
        }));
    }

    fn mesh(&self, kind: &SurfaceKind) -> Mesh {
        let of_each = |part: fn(&Corner) -> [u8; 4]| self.corners.iter().map(part).collect();
        Mesh {
            textures: kind.textures.clone(),
            mix: match kind.mix {
                Mix::Single => MeshMix::Single,
                Mix::Overlay => MeshMix::Overlay,
                Mix::Weights => MeshMix::Weights,
            },
            look: kind.look,
            two_sided: kind.two_sided,
            strength: 1.0,
            places: self.corners.iter().map(|corner| corner.at).collect(),
            normals: self.corners.iter().map(|corner| corner.normal).collect(),
            uvs: (0..kind.textures.len())
                .map(|layer| {
                    self.corners
                        .iter()
                        .map(|corner| corner.uvs[layer])
                        .collect()
                })
                .collect(),
            colors: of_each(|corner| corner.color),
            weights: (kind.mix == Mix::Weights).then(|| of_each(|corner| corner.weights)),
            weight_map: None,
            triangles: self.triangles.clone(),
            instances: None,
        }
    }
}

fn bits(corner: &Corner) -> Vec<u32> {
    let floats = corner
        .at
        .iter()
        .chain(&corner.normal)
        .chain(corner.uvs.as_flattened());
    floats
        .map(|part| part.to_bits())
        .chain([corner.color, corner.weights].map(u32::from_le_bytes))
        .collect()
}

fn scale(place: &Place) -> f32 {
    let [x, y, z] = place.turn([1.0, 0.0, 0.0]);
    (x * x + y * y + z * z).sqrt()
}

struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    fn of<'a>(places: impl IntoIterator<Item = &'a [f32; 3]>) -> Self {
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

    fn longest(&self) -> f32 {
        (0..3)
            .map(|axis| self.max[axis] - self.min[axis])
            .fold(0.0, f32::max)
    }
}

#[derive(Default)]
struct Data(Vec<u8>);

impl Data {
    fn add(&mut self, mesh: &Mesh, missing: &BTreeSet<u32>) -> MeshHeader {
        let bounds = Bounds::of(&mesh.places);
        let size = bounds.longest().max(f32::EPSILON);
        let steps = |place: &[f32; 3]| -> [u16; 4] {
            array::from_fn(|axis| match axis {
                3 => 0,
                _ => ((place[axis] - bounds.min[axis]) / size * f32::from(u16::MAX)).round() as u16,
            })
        };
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
        let wide = mesh.places.len() >= usize::from(u16::MAX);
        let corners = mesh.triangles.as_flattened();
        MeshHeader {
            vertices: mesh.places.len(),
            position: self.put(
                mesh.places
                    .iter()
                    .flat_map(steps)
                    .flat_map(u16::to_le_bytes),
            ),
            origin: bounds.min,
            size,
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

    fn put(&mut self, bytes: impl IntoIterator<Item = u8>) -> usize {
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

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::GzDecoder;
    use serde_json::Value;

    use super::*;

    const CENTRE: [f32; 2] = [1000.0, 500.0];
    const FLOOR: f32 = 40.0;
    const RADIUS: f32 = 80.0;
    const TEXTURE: u32 = 7;

    /// A level 10 × 10 yd square whose lowest corner lies at `at`, in log coordinates.
    fn square([x, y, z]: [f32; 3]) -> Vec<Triangle> {
        let corner = |dx: f32, dy: f32| Corner {
            at: [x + dx, y + dy, z],
            normal: [0.0, 0.0, 1.0],
            uvs: [[dx, dy]; 4],
            color: [127, 127, 127, 255],
            weights: [255, 0, 0, 0],
        };
        let (a, b, c, d) = (
            corner(0.0, 0.0),
            corner(10.0, 0.0),
            corner(10.0, 10.0),
            corner(0.0, 10.0),
        );
        [[a, b, c], [a, c, d]]
            .map(|corners| Triangle {
                corners,
                material: 0,
            })
            .to_vec()
    }

    fn stone() -> Material {
        Material {
            layers: vec![TEXTURE],
            mix: Mix::Single,
            look: Look::Solid,
            two_sided: false,
        }
    }

    /// A barrel of one triangle, `size` yards long.
    fn barrel(size: f32) -> PropPart {
        PropPart {
            texture: 8,
            look: Look::Solid,
            two_sided: false,
            strength: 1.0,
            places: vec![[0.0; 3], [size, 0.0, 0.0], [0.0, size, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0; 2]; 3],
            triangles: vec![[0, 1, 2]],
        }
    }

    fn builder() -> RoomBuilder {
        RoomBuilder::new(CENTRE, FLOOR, RADIUS)
    }

    /// The header's meshes and the data after it.
    fn unpacked(file: &[u8]) -> (Vec<Value>, Vec<u8>) {
        let mut bytes = Vec::new();
        GzDecoder::new(file).read_to_end(&mut bytes).unwrap();
        let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let header: Value = serde_json::from_slice(&bytes[4..4 + length]).unwrap();
        assert_eq!(length % 4, 0);
        (
            header["meshes"].as_array().unwrap().clone(),
            bytes.split_off(4 + length),
        )
    }

    fn meshes(room: &RoomBuilder) -> Vec<Value> {
        unpacked(&room.finish(&BTreeSet::new()).unwrap()).0
    }

    #[test]
    fn a_room_file_can_be_read_back() {
        let mut room = builder();
        room.add_triangles(&square([1020.0, 490.0, 42.0]), &[stone()]);

        let (meshes, data) = unpacked(&room.finish(&BTreeSet::new()).unwrap());

        let [mesh] = &meshes[..] else {
            panic!("{meshes:?}");
        };
        assert_eq!(
            (&mesh["vertices"], &mesh["count"]),
            (&Value::from(4), &Value::from(6))
        );
        assert_eq!(mesh["textures"], Value::from(vec![TEXTURE]));
        let at = |field: &Value| field.as_u64().unwrap() as usize;
        for offset in [
            &mesh["position"],
            &mesh["normal"],
            &mesh["uvs"][0],
            &mesh["color"],
            &mesh["indices"],
        ] {
            assert_eq!(at(offset) % 4, 0);
        }
        let size = mesh["size"].as_f64().unwrap();
        let farthest: Vec<f64> = (0..3)
            .map(|axis| {
                let steps = (0..4).map(|vertex| {
                    let at = at(&mesh["position"]) + vertex * 8 + axis * 2;
                    u16::from_le_bytes([data[at], data[at + 1]])
                });
                let farthest = f64::from(steps.max().unwrap()) / f64::from(u16::MAX);
                mesh["origin"][axis].as_f64().unwrap() + farthest * size
            })
            .collect();
        for (part, wanted) in farthest.iter().zip([30.0, 0.0, 2.0]) {
            assert!((part - wanted).abs() < 0.005, "{farthest:?}");
        }
    }

    #[test]
    fn what_lies_outside_the_room_is_left_out() {
        let mut room = builder();
        room.add_triangles(&square([1090.0, 500.0, FLOOR]), &[stone()]);
        room.add_triangles(&square([1000.0, 500.0, FLOOR + 100.0]), &[stone()]);
        room.add_props(&[barrel(1.0)], &[Place::moved([1000.0, 590.0, FLOOR])]);

        assert!(meshes(&room).is_empty());
    }

    #[test]
    fn a_prop_used_twice_is_stored_once() {
        let mut room = builder();
        let places = [
            Place::moved([1000.0, 500.0, 40.0]),
            Place::moved([1010.0, 500.0, 41.0]),
        ];
        room.add_props(&[barrel(1.0)], &places);

        let (meshes, data) = unpacked(&room.finish(&BTreeSet::new()).unwrap());

        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0]["instanceCount"], 2);
        let second = meshes[0]["instances"].as_u64().unwrap() as usize + 12 * 4;
        let moved: Vec<f32> = [3, 7, 11]
            .map(|at| second + at * 4)
            .map(|at| f32::from_le_bytes(data[at..at + 4].try_into().unwrap()))
            .to_vec();
        assert_eq!(moved, [10.0, 0.0, 1.0]);
    }

    #[test]
    fn a_texture_that_cannot_be_shown_is_left_open() {
        let mut room = builder();
        room.add_triangles(&square([1000.0, 500.0, FLOOR]), &[stone()]);

        let (meshes, _) = unpacked(&room.finish(&BTreeSet::from([TEXTURE])).unwrap());

        assert_eq!(meshes[0]["textures"], Value::from(vec![Value::Null]));
    }

    #[test]
    fn a_layer_without_a_texture_leaves_its_share_to_the_others() {
        let material = Material {
            layers: vec![1, 2, 0, 0],
            mix: Mix::Weights,
            ..stone()
        };
        let mut triangles = square([1000.0, 500.0, FLOOR]);
        for corner in triangles.iter_mut().flat_map(|all| &mut all.corners) {
            corner.weights = [51, 51, 153, 0];
        }
        let mut faded = triangles.clone();
        for corner in faded.iter_mut().flat_map(|all| &mut all.corners) {
            corner.weights = [0, 0, 255, 0];
        }
        let mut room = builder();
        room.add_triangles(&triangles, std::slice::from_ref(&material));
        let mut faded_room = builder();
        faded_room.add_triangles(&faded, &[material]);

        assert_eq!(first_weights(&room, &[]), [128, 128, 0, 0]);
        assert_eq!(first_weights(&faded_room, &[]), [255, 0, 0, 0]);
    }

    fn first_weights(room: &RoomBuilder, missing: &[u32]) -> [u8; 4] {
        let missing = missing.iter().copied().collect();
        let (meshes, data) = unpacked(&room.finish(&missing).unwrap());
        let at = meshes[0]["weights"].as_u64().unwrap() as usize;
        data[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn a_layer_that_shows_nowhere_on_a_triangle_splits_no_corners() {
        let material = Material {
            layers: vec![1, 2, 3, 4],
            mix: Mix::Weights,
            ..stone()
        };
        let mut triangles = square([1000.0, 500.0, FLOOR]);
        for (index, corner) in triangles
            .iter_mut()
            .flat_map(|all| &mut all.corners)
            .enumerate()
        {
            corner.weights = [255, 0, 0, 0];
            corner.uvs[3] = [index as f32, 0.5];
        }
        let corners_with = |mix, layers| {
            let mut room = builder();
            let material = Material {
                mix,
                layers,
                ..material.clone()
            };
            room.add_triangles(&triangles, &[material]);
            meshes(&room)[0]["vertices"].as_u64().unwrap()
        };

        assert_eq!(corners_with(Mix::Weights, vec![1, 2, 3, 4]), 4);
        assert_eq!(corners_with(Mix::Overlay, vec![1, 2]), 4);
    }

    #[test]
    fn a_missing_texture_leaves_its_share_to_the_others() {
        let material = Material {
            layers: vec![1, 2, 3, 4],
            mix: Mix::Weights,
            ..stone()
        };
        let mut triangles = square([1000.0, 500.0, FLOOR]);
        for corner in triangles.iter_mut().flat_map(|all| &mut all.corners) {
            corner.weights = [0, 51, 51, 153];
        }
        let mut room = builder();
        room.add_triangles(&triangles, &[material]);

        assert_eq!(first_weights(&room, &[4]), [0, 128, 128, 0]);
    }

    #[test]
    fn a_mask_is_needed_only_where_transparency_shows() {
        let overlay = Material {
            layers: vec![1, 2],
            mix: Mix::Overlay,
            ..stone()
        };
        let leaves = Material {
            layers: vec![3],
            look: Look::CutOut,
            ..stone()
        };
        let mut room = builder();
        room.add_triangles(&square([1000.0, 500.0, FLOOR]), &[overlay]);
        room.add_triangles(&square([1000.0, 500.0, FLOOR]), &[leaves]);

        assert_eq!(
            room.textures(),
            BTreeMap::from([(1, false), (2, true), (3, true)])
        );
    }

    /// The lowest and highest place of the only mesh.
    fn extent(room: &RoomBuilder) -> [[f32; 3]; 2] {
        let [mesh] = &room.meshes()[..] else {
            panic!("not one mesh");
        };
        let bounds = Bounds::of(&mesh.places);
        [bounds.min, bounds.max]
    }

    #[test]
    fn a_surface_ends_at_the_edge_of_the_room() {
        let mut room = builder();
        room.add_triangles(&square([1075.0, 500.0, FLOOR]), &[stone()]);

        assert_eq!(extent(&room), [[75.0, 0.0, 0.0], [RADIUS, 10.0, 0.0]]);
        let meshes = room.meshes();
        for (place, uv) in meshes[0].places.iter().zip(&meshes[0].uvs[0]) {
            assert_eq!([place[0] - 75.0, place[1]], *uv);
        }
    }

    #[test]
    fn a_liquid_has_its_texture_or_else_its_colour() {
        let level = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]
            .map(|[x, y]| [1000.0 + x, 500.0 + y, FLOOR]);
        let far = level.map(|[x, y, z]| [x + 100.0, y, z]);
        let liquid = |texture| LiquidKind {
            texture,
            color: [115, 179, 23],
        };
        let mut room = builder();
        room.add_liquid(&[level, far], &liquid(None));
        room.add_liquid(&[level], &liquid(Some(TEXTURE)));

        let (meshes, data) = unpacked(&room.finish(&BTreeSet::new()).unwrap());

        let textures: Vec<&Value> = meshes.iter().map(|mesh| &mesh["textures"][0]).collect();
        assert_eq!(textures, [&Value::Null, &Value::from(TEXTURE)]);
        assert!(meshes.iter().all(|mesh| mesh["look"] == "liquid"));
        assert_eq!(meshes[0]["count"], 6);
        let color = meshes[0]["color"].as_u64().unwrap() as usize;
        assert_eq!(data[color..color + 3], [115, 179, 23]);
    }

    #[test]
    fn a_floor_prop_is_a_surface_that_starts_where_it_stands() {
        let mut room = builder();
        room.add_floor_prop(&[barrel(4.0)], &Place::moved([1020.0, 490.0, FLOOR + 2.0]));

        let [floor] = &meshes(&room)[..] else {
            panic!("one mesh expected");
        };
        assert_eq!(floor["instances"], Value::Null);
        assert_eq!(floor["textures"], Value::from(vec![8]));
        assert_eq!(floor["origin"], Value::from(vec![20.0, -10.0, 2.0]));
    }

    #[test]
    fn small_props_can_be_dropped() {
        let mut room = builder();
        let place = Place::moved([1000.0, 500.0, FLOOR]);
        room.add_props(&[barrel(0.4)], &[place, place.of(&Place::scaled(5.0))]);

        room.drop_small_props(1.0);

        assert_eq!(meshes(&room)[0]["instanceCount"], 1);
    }
}
