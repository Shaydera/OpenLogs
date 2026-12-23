use std::collections::BTreeMap;

use openlogs_gamedata::{Corner, MapTile, RaidRoom, Triangle};

use crate::texture::Image;

const PX_PER_YD: f32 = 8.0;
/// Every pixel is the average of this many samples in each direction.
const SAMPLES: usize = 2;
/// Walls steeper than this would show as smeared slivers.
const MIN_UPWARD: f32 = 0.02;
/// Brightness of a vertical face; a level one has 1.
const WALL_LIGHT: f32 = 0.45;

/// How a material looks: its texture in every stored size, largest first.
pub struct Surface {
    pub sizes: Vec<Image>,
    pub cut_out: bool,
}

/// The triangles that face up and reach below the room's ceiling.
pub fn floor_triangles(room: &RaidRoom, triangles: &[Triangle]) -> Vec<Triangle> {
    triangles
        .iter()
        .filter(|triangle| {
            upward(triangle) > MIN_UPWARD
                && triangle
                    .corners
                    .iter()
                    .any(|corner| corner.at[2] < room.cut_at)
        })
        .copied()
        .collect()
}

/// The room's floor from above with north at the top, and where it lies; `None` without triangles.
pub fn draw_floor(
    room: &RaidRoom,
    file: u32,
    triangles: &[Triangle],
    surfaces: &BTreeMap<usize, Surface>,
) -> Option<(MapTile, Image)> {
    let mut canvas = Canvas::around(room, triangles)?;
    for triangle in triangles {
        if let Some(surface) = surfaces.get(&triangle.material) {
            canvas.draw(room, triangle, surface);
        }
    }
    let image = canvas.averaged();
    let tile = MapTile {
        file,
        min_x: canvas.north - image.height as f32 / PX_PER_YD,
        max_x: canvas.north,
        min_y: canvas.west - image.width as f32 / PX_PER_YD,
        max_y: canvas.west,
    };
    Some((tile, image))
}

/// The vertical part of the triangle's normal: 1 for a level floor, negative seen from below.
fn upward(triangle: &Triangle) -> f32 {
    let [a, b, c] = triangle.corners.map(|corner| corner.at);
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = normal.iter().map(|part| part * part).sum::<f32>().sqrt();
    if length > 0.0 {
        normal[2] / length
    } else {
        0.0
    }
}

/// Twice the signed area of the triangle `a`, `b`, `c`.
fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

struct Canvas {
    north: f32,
    west: f32,
    /// In samples; both sides are multiples of `SAMPLES`.
    width: usize,
    height: usize,
    top: Vec<f32>,
    rgb: Vec<[f32; 3]>,
}

impl Canvas {
    const PER_YD: f32 = PX_PER_YD * SAMPLES as f32;

    fn around(room: &RaidRoom, triangles: &[Triangle]) -> Option<Self> {
        let places: Vec<[f32; 2]> = triangles
            .iter()
            .flat_map(|triangle| triangle.corners)
            .filter(|corner| corner.at[2] < room.cut_at)
            .map(|corner| room.to_log([corner.at[0], corner.at[1]]))
            .collect();
        let first = *places.first()?;
        let (low, high) = places.iter().fold((first, first), |(low, high), &[x, y]| {
            (
                [low[0].min(x), low[1].min(y)],
                [high[0].max(x), high[1].max(y)],
            )
        });
        let samples =
            |axis: usize| ((high[axis] - low[axis]) * PX_PER_YD).ceil().max(1.0) as usize * SAMPLES;
        let (width, height) = (samples(1), samples(0));
        Some(Self {
            north: high[0],
            west: high[1],
            width,
            height,
            top: vec![f32::NEG_INFINITY; width * height],
            rgb: vec![[0.0; 3]; width * height],
        })
    }

    fn draw(&mut self, room: &RaidRoom, triangle: &Triangle, surface: &Surface) {
        let [a, b, c] = triangle.corners.map(|corner| {
            let [x, y] = room.to_log([corner.at[0], corner.at[1]]);
            [
                (self.west - y) * Self::PER_YD,
                (self.north - x) * Self::PER_YD,
            ]
        });
        let area = cross(a, b, c);
        if area == 0.0 {
            return;
        }
        let light = WALL_LIGHT + (1.0 - WALL_LIGHT) * upward(triangle);
        let texture = size_for(surface, triangle, area);
        let span = |axis: usize, end: usize| {
            let values = [a[axis], b[axis], c[axis]];
            let low = values.into_iter().fold(f32::INFINITY, f32::min);
            let high = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
            low.max(0.0) as usize..(high.max(0.0).ceil() as usize).min(end)
        };
        for row in span(1, self.height) {
            for column in span(0, self.width) {
                let sample = [column as f32 + 0.5, row as f32 + 0.5];
                let weights = [
                    cross(b, c, sample) / area,
                    cross(c, a, sample) / area,
                    cross(a, b, sample) / area,
                ];
                if weights.iter().any(|&weight| weight < 0.0) {
                    continue;
                }
                let blend = |part: fn(&Corner) -> f32| -> f32 {
                    triangle
                        .corners
                        .iter()
                        .zip(weights)
                        .map(|(corner, weight)| part(corner) * weight)
                        .sum()
                };
                let height = blend(|corner| corner.at[2]);
                let at = row * self.width + column;
                if height >= room.cut_at || height <= self.top[at] {
                    continue;
                }
                let [r, g, b, alpha] = texel(
                    texture,
                    blend(|corner| corner.uv[0]),
                    blend(|corner| corner.uv[1]),
                );
                if surface.cut_out && alpha < 128 {
                    continue;
                }
                self.top[at] = height;
                self.rgb[at] = [r, g, b].map(|part| f32::from(part) * light);
            }
        }
    }

    fn averaged(&self) -> Image {
        let (width, height) = (self.width / SAMPLES, self.height / SAMPLES);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for row in 0..height {
            for column in 0..width {
                let mut sum = [0.0; 3];
                for y in 0..SAMPLES {
                    for x in 0..SAMPLES {
                        let at = (row * SAMPLES + y) * self.width + column * SAMPLES + x;
                        for (sum, part) in sum.iter_mut().zip(self.rgb[at]) {
                            *sum += part;
                        }
                    }
                }
                rgba.extend(sum.map(|part| (part / (SAMPLES * SAMPLES) as f32).round() as u8));
                rgba.push(u8::MAX);
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }
}

/// The stored size with about one texel per sample over a triangle of `area` (doubled) samples.
fn size_for<'a>(surface: &'a Surface, triangle: &Triangle, area: f32) -> &'a Image {
    let [a, b, c] = triangle.corners.map(|corner| corner.uv);
    let full = &surface.sizes[0];
    let texels = cross(a, b, c).abs() * (full.width * full.height) as f32;
    let halvings = (texels / area.abs()).log2() / 2.0;
    &surface.sizes[(halvings.round().max(0.0) as usize).min(surface.sizes.len() - 1)]
}

fn texel(image: &Image, u: f32, v: f32) -> [u8; 4] {
    let index =
        |part: f32, side: usize| ((part.rem_euclid(1.0) * side as f32) as usize).min(side - 1);
    let at = (index(v, image.height) * image.width + index(u, image.width)) * 4;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const HOLE: [u8; 4] = [0, 0, 0, 0];

    const ROOM: RaidRoom = RaidRoom {
        encounters: &[],
        building: 0,
        group: 0,
        origin: [1000.0, 500.0],
        turned_deg: 0.0,
        cut_at: 50.0,
    };

    fn surface(color: [u8; 4]) -> Surface {
        Surface {
            sizes: vec![Image {
                width: 1,
                height: 1,
                rgba: color.to_vec(),
            }],
            cut_out: true,
        }
    }

    /// A level 10 × 10 yd square seen from above, its lowest corner at `x`, `y`.
    fn square(x: f32, y: f32, height: f32, material: usize) -> Vec<Triangle> {
        let corner = |dx: f32, dy: f32| Corner {
            at: [x + dx, y + dy, height],
            uv: [dx / 10.0, dy / 10.0],
        };
        let (a, b, c, d) = (
            corner(0.0, 0.0),
            corner(10.0, 0.0),
            corner(10.0, 10.0),
            corner(0.0, 10.0),
        );
        [[a, b, c], [a, c, d]]
            .map(|corners| Triangle { corners, material })
            .to_vec()
    }

    fn seen_from_below(mut triangles: Vec<Triangle>) -> Vec<Triangle> {
        for triangle in &mut triangles {
            triangle.corners.swap(0, 1);
        }
        triangles
    }

    fn color_at(image: &Image, across: f32, down: f32) -> [u8; 4] {
        let column = (across * image.width as f32) as usize;
        let row = (down * image.height as f32) as usize;
        let at = (row * image.width + column) * 4;
        image.rgba[at..at + 4].try_into().unwrap()
    }

    fn draw(room: &RaidRoom, triangles: &[Triangle]) -> (MapTile, Image) {
        let surfaces = BTreeMap::from([(0, surface(RED)), (1, surface(BLUE)), (2, surface(HOLE))]);
        draw_floor(room, 7, &floor_triangles(room, triangles), &surfaces).unwrap()
    }

    #[test]
    fn the_ceiling_does_not_hide_the_floor() {
        let floor = square(0.0, 0.0, 0.0, 0);
        let ceiling = seen_from_below(square(0.0, 0.0, 40.0, 1));
        let roof = square(0.0, 0.0, 60.0, 1);

        let (_, image) = draw(&ROOM, &[roof, floor, ceiling].concat());

        assert_eq!(color_at(&image, 0.5, 0.5), RED);
    }

    #[test]
    fn holes_in_a_texture_show_what_lies_below() {
        let floor = square(0.0, 0.0, 0.0, 0);
        let leaves = square(0.0, 0.0, 10.0, 2);

        let (_, image) = draw(&ROOM, &[floor, leaves].concat());

        assert_eq!(color_at(&image, 0.5, 0.5), RED);
    }

    #[test]
    fn a_turned_building_is_drawn_north_up_where_the_log_has_it() {
        let turned = RaidRoom {
            turned_deg: 90.0,
            ..ROOM
        };
        let (near, far) = (square(0.0, 0.0, 0.0, 0), square(10.0, 0.0, 0.0, 1));

        let (tile, image) = draw(&turned, &[near, far].concat());

        for (bound, yards) in [
            (tile.min_x, 990.0),
            (tile.max_x, 1000.0),
            (tile.min_y, 500.0),
            (tile.max_y, 520.0),
        ] {
            assert!((bound - yards).abs() < 0.2, "{tile:?}");
        }
        assert_eq!(color_at(&image, 0.25, 0.5), BLUE);
        assert_eq!(color_at(&image, 0.75, 0.5), RED);
    }
}
