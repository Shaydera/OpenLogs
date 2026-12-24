use openlogs_gamedata::{Ground, ground};

const HEADER_BYTES: usize = 128;
const CORNERS: usize = 145;
const PLAIN_LAYER: u32 = 0x100;
const PACKED_LAYER: u32 = 0x300;

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk: Vec<u8> = name.iter().rev().copied().collect();
    chunk.extend((data.len() as u32).to_le_bytes());
    chunk.extend(data);
    chunk
}

fn ids(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// One piece of ground whose north-west corner is at (200, 300, 100) and 5 yd higher than the
/// rest; bits of `holes` leave out squares of it.
fn terrain(holes: u16) -> Vec<u8> {
    let mut data = vec![0; HEADER_BYTES];
    data[0x3C..0x3E].copy_from_slice(&holes.to_le_bytes());
    for (at, part) in [(0x68, 200.0f32), (0x6C, 300.0), (0x70, 100.0)] {
        data[at..at + 4].copy_from_slice(&part.to_le_bytes());
    }
    let mut heights = [0.0f32; CORNERS];
    heights[0] = 5.0;
    let heights: Vec<u8> = heights.iter().flat_map(|part| part.to_le_bytes()).collect();
    data.extend(chunk(b"MCVT", &heights));
    data.extend(chunk(b"MCNR", &[0, 0, 127].repeat(CORNERS)));
    chunk(b"MCNK", &data)
}

/// Texture 70 with 71 on top, as strongly as `strengths` says.
fn textures(second_layer: u32, strengths: &[u8]) -> Vec<u8> {
    layered(&[0, 0, 0, 0, 1, second_layer, 0, 0], strengths)
}

fn layered(layers: &[u32], strengths: &[u8]) -> Vec<u8> {
    let piece = [chunk(b"MCLY", &ids(layers)), chunk(b"MCAL", strengths)].concat();
    let files: Vec<u32> = (70..80).collect();
    [chunk(b"MDID", &ids(&files)), chunk(b"MCNK", &piece)].concat()
}

fn read(terrain: &[u8], textures: &[u8]) -> Ground {
    ground(terrain, textures).unwrap().remove(0)
}

#[test]
fn ground_rises_as_the_heights_say() {
    let ground = read(&terrain(0), &textures(PLAIN_LAYER, &[0; 4096]));

    let (first, last) = (ground.corners[0], ground.corners[CORNERS - 1]);
    assert_eq!(first.at, [200.0, 300.0, 105.0]);
    for (part, wanted) in last.at.into_iter().zip([166.667, 266.667, 100.0]) {
        assert!((part - wanted).abs() < 0.01, "{last:?}");
    }
    assert_eq!(first.normal, [0.0, 0.0, 1.0]);
    assert_eq!(ground.layers, [70, 71]);
    assert_eq!(ground.triangles.len(), 8 * 8 * 4);
}

#[test]
fn a_hole_in_the_ground_has_no_triangles() {
    let ground = read(&terrain(1), &textures(PLAIN_LAYER, &[0; 4096]));

    assert_eq!(ground.triangles.len(), (8 * 8 - 4) * 4);
    let in_the_hole = 9;
    assert!(
        !ground
            .triangles
            .iter()
            .any(|corners| corners.contains(&in_the_hole))
    );
}

#[test]
fn of_more_than_four_layers_the_strongest_are_kept() {
    let strengths = [40u8, 5, 60, 100];
    let mut layers = vec![0, 0, 0, 0];
    for layer in 0..4 {
        layers.extend([layer + 1, PLAIN_LAYER, layer * 4096, 0]);
    }
    let maps: Vec<u8> = strengths.iter().flat_map(|&part| [part; 4096]).collect();

    let ground = read(&terrain(0), &layered(&layers, &maps));

    assert_eq!(ground.layers, [70, 71, 73, 74]);
    assert_eq!(ground.weights[0], [51, 41, 61, 102]);
}

#[test]
fn packed_and_plain_layer_strengths_read_the_same() {
    const COPY_TWO: u8 = 2;
    const REPEAT: u8 = 0x80;
    let mut plain = vec![40; 4096];
    plain[..2].copy_from_slice(&[10, 20]);
    let mut packed = vec![COPY_TWO, 10, 20];
    let mut left = 4094;
    while left > 0 {
        let run = left.min(127);
        packed.extend([REPEAT | run as u8, 40]);
        left -= run;
    }

    let plain = read(&terrain(0), &textures(PLAIN_LAYER, &plain));
    let packed = read(&terrain(0), &textures(PACKED_LAYER, &packed));

    assert_eq!(plain.weights[..2], [[245, 10, 0, 0], [235, 20, 0, 0]]);
    assert_eq!(plain.weights, packed.weights);
}
