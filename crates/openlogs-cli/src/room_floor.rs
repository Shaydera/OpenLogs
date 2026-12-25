use std::array;
use std::collections::BTreeMap;

use openlogs_gamedata::{Corner, MapTile, Mix, Triangle};

use crate::texture::Image;

const PX_PER_YD: f32 = 8.0;
/// Every pixel is the average of this many samples in each direction.
const SAMPLES: usize = 2;
/// Walls steeper than this would show as smeared slivers.
const MIN_UPWARD: f32 = 0.02;
/// Brightness of a vertical face; a level one has 1.
const WALL_LIGHT: f32 = 0.45;

/// How a material looks: each of its textures in every stored size, largest first.
pub struct Surface {
    pub layers: Vec<Vec<Image>>,
    pub mix: Mix,
    pub cut_out: bool,
}

/// The triangles that face up and reach below `cut_at`, the room's ceiling.
pub fn floor_triangles(cut_at: f32, triangles: &[Triangle]) -> Vec<Triangle> {
    triangles
        .iter()
        .filter(|triangle| {
            upward(triangle) > MIN_UPWARD
                && triangle.corners.iter().any(|corner| corner.at[2] < cut_at)
        })
        .copied()
        .collect()
}

/// Water with its `squares` in log coordinates, as triangles that face up.
pub fn water_triangles(squares: &[[[f32; 3]; 4]], material: usize) -> Vec<Triangle> {
    squares
        .iter()
        .flat_map(|square| {
            let [a, b, c, d] = square.map(|at| Corner {
                at,
                normal: [0.0, 0.0, 1.0],
                uvs: [[0.0; 2]; 4],
                color: [u8::MAX; 4],
                weights: [0; 4],
            });
            [[a, b, c], [a, c, d]]
        })
        .map(|corners| {
            let mut triangle = Triangle { corners, material };
            if upward(&triangle) < 0.0 {
                triangle.corners.swap(1, 2);
            }
            triangle
        })
        .collect()
}

/// The room's floor below `cut_at` from above with north at the top, and where it lies; `None`
/// without triangles, which are in log coordinates.
pub fn draw_floor(
    cut_at: f32,
    file: u32,
    triangles: &[Triangle],
    surfaces: &BTreeMap<usize, Surface>,
) -> Option<(MapTile, Image)> {
    let mut canvas = Canvas::around(cut_at, triangles)?;
    for triangle in triangles {
        if let Some(surface) = surfaces.get(&triangle.material) {
            canvas.draw(cut_at, triangle, surface);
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

    fn around(cut_at: f32, triangles: &[Triangle]) -> Option<Self> {
        let places: Vec<[f32; 2]> = triangles
            .iter()
            .flat_map(|triangle| triangle.corners)
            .filter(|corner| corner.at[2] < cut_at)
            .map(|corner| [corner.at[0], corner.at[1]])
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

    fn draw(&mut self, cut_at: f32, triangle: &Triangle, surface: &Surface) {
        let [a, b, c] = triangle.corners.map(|corner| {
            let [x, y, _] = corner.at;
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
        let textures: Vec<&Image> = surface
            .layers
            .iter()
            .enumerate()
            .map(|(layer, sizes)| size_for(sizes, layer, triangle, area))
            .collect();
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
                let height: f32 = triangle
                    .corners
                    .iter()
                    .zip(weights)
                    .map(|(corner, weight)| corner.at[2] * weight)
                    .sum();
                let at = row * self.width + column;
                if height >= cut_at || height <= self.top[at] {
                    continue;
                }
                let corner = blended(triangle, weights);
                let texels: Vec<[u8; 4]> = textures
                    .iter()
                    .zip(corner.uvs)
                    .map(|(texture, [u, v])| texel(texture, u, v))
                    .collect();
                if surface.cut_out && texels[0][3] < 128 {
                    continue;
                }
                self.top[at] = height;
                self.rgb[at] = mixed(surface.mix, &texels, &corner).map(|part| part * light);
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

/// What the corners say about one place in a triangle.
struct Blended {
    uvs: [[f32; 2]; 4],
    /// The first texture's part of a [`Mix::Overlay`], from 0 to 1.
    strength: f32,
    weights: [f32; 4],
}

fn blended(triangle: &Triangle, weights: [f32; 3]) -> Blended {
    let blend = |part: &dyn Fn(&Corner) -> f32| -> f32 {
        triangle
            .corners
            .iter()
            .zip(weights)
            .map(|(corner, weight)| part(corner) * weight)
            .sum()
    };
    let share = |byte: u8| f32::from(byte) / f32::from(u8::MAX);
    Blended {
        uvs: array::from_fn(|set| array::from_fn(|axis| blend(&|corner| corner.uvs[set][axis]))),
        strength: blend(&|corner| share(corner.color[3])),
        weights: array::from_fn(|layer| blend(&|corner| share(corner.weights[layer]))),
    }
}

/// The colour of the material's textures together.
fn mixed(mix: Mix, texels: &[[u8; 4]], corner: &Blended) -> [f32; 3] {
    let shares = match mix {
        Mix::Single => [1.0, 0.0, 0.0, 0.0],
        Mix::Overlay => {
            let covered = (1.0 - corner.strength) * f32::from(texels[1][3]) / f32::from(u8::MAX);
            [1.0 - covered, covered, 0.0, 0.0]
        }
        Mix::Weights => corner.weights,
    };
    array::from_fn(|part| {
        texels
            .iter()
            .zip(shares)
            .map(|(texel, share)| f32::from(texel[part]) * share)
            .sum()
    })
}

/// The stored size with about one texel per sample over a triangle of `area` (doubled) samples.
fn size_for<'a>(sizes: &'a [Image], layer: usize, triangle: &Triangle, area: f32) -> &'a Image {
    let [a, b, c] = triangle.corners.map(|corner| corner.uvs[layer]);
    let full = &sizes[0];
    let texels = cross(a, b, c).abs() * (full.width * full.height) as f32;
    let halvings = (texels / area.abs()).log2() / 2.0;
    &sizes[(halvings.round().max(0.0) as usize).min(sizes.len() - 1)]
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
    use openlogs_gamedata::Place;

    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const HOLE: [u8; 4] = [0, 0, 0, 0];

    const CUT_AT: f32 = 50.0;

    fn one_pixel(color: [u8; 4]) -> Vec<Image> {
        vec![Image {
            width: 1,
            height: 1,
            rgba: color.to_vec(),
        }]
    }

    fn surface(color: [u8; 4]) -> Surface {
        Surface {
            layers: vec![one_pixel(color)],
            mix: Mix::Single,
            cut_out: true,
        }
    }

    /// A level 10 × 10 yd square seen from above, its lowest corner at `x`, `y`.
    fn square(x: f32, y: f32, height: f32, material: usize) -> Vec<Triangle> {
        let corner = |dx: f32, dy: f32| Corner {
            at: [x + dx, y + dy, height],
            normal: [0.0, 0.0, 1.0],
            uvs: [[dx / 10.0, dy / 10.0]; 4],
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

    fn draw(triangles: &[Triangle]) -> (MapTile, Image) {
        let surfaces = BTreeMap::from([(0, surface(RED)), (1, surface(BLUE)), (2, surface(HOLE))]);
        draw_floor(CUT_AT, 7, &floor_triangles(CUT_AT, triangles), &surfaces).unwrap()
    }

    #[test]
    fn the_ceiling_does_not_hide_the_floor() {
        let floor = square(0.0, 0.0, 0.0, 0);
        let ceiling = seen_from_below(square(0.0, 0.0, 40.0, 1));
        let roof = square(0.0, 0.0, 60.0, 1);

        let (_, image) = draw(&[roof, floor, ceiling].concat());

        assert_eq!(color_at(&image, 0.5, 0.5), RED);
    }

    #[test]
    fn holes_in_a_texture_show_what_lies_below() {
        let floor = square(0.0, 0.0, 0.0, 0);
        let leaves = square(0.0, 0.0, 10.0, 2);

        let (_, image) = draw(&[floor, leaves].concat());

        assert_eq!(color_at(&image, 0.5, 0.5), RED);
    }

    #[test]
    fn a_turned_building_is_drawn_north_up_where_the_log_has_it() {
        let quarter_turn = Place([
            [0.0, -1.0, 0.0, 1000.0],
            [1.0, 0.0, 0.0, 500.0],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        let (near, far) = (square(0.0, 0.0, 0.0, 0), square(10.0, 0.0, 0.0, 1));
        let placed: Vec<Triangle> = [near, far]
            .concat()
            .iter()
            .map(|triangle| triangle.placed(&quarter_turn))
            .collect();

        let (tile, image) = draw(&placed);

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

    #[test]
    fn water_covers_the_ground_below_it_but_not_what_stands_out() {
        let bed = [square(0.0, 0.0, 0.0, 0), square(0.0, 10.0, 0.0, 0)].concat();
        let platform = square(0.0, 0.0, 20.0, 0);
        let lake = [[0.0, 0.0], [0.0, 20.0], [10.0, 20.0], [10.0, 0.0]].map(|[x, y]| [x, y, 10.0]);
        let mut turned = lake;
        turned.reverse();

        for water in [lake, turned] {
            let (_, image) =
                draw(&[bed.clone(), platform.clone(), water_triangles(&[water], 1)].concat());

            assert_eq!(color_at(&image, 0.25, 0.5), BLUE);
            assert_eq!(color_at(&image, 0.75, 0.5), RED);
        }
    }

    #[test]
    fn two_layers_blend_by_the_corner_strength() {
        let mut floor = square(0.0, 0.0, 0.0, 0);
        for corner in floor.iter_mut().flat_map(|half| &mut half.corners) {
            corner.color[3] = 51;
        }
        let overlay = Surface {
            layers: vec![one_pixel(RED), one_pixel(BLUE)],
            mix: Mix::Overlay,
            cut_out: false,
        };

        let (_, image) = draw_floor(CUT_AT, 7, &floor, &BTreeMap::from([(0, overlay)])).unwrap();

        assert_eq!(color_at(&image, 0.5, 0.5), [51, 0, 204, 255]);
    }
}
