use openlogs_gamedata::{RaidMapError, building, group_triangles};

const GROUP_HEADER_BYTES: usize = 68;

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk: Vec<u8> = name.iter().rev().copied().collect();
    chunk.extend((data.len() as u32).to_le_bytes());
    chunk.extend(data);
    chunk
}

fn floats(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn indices(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// A run of indices drawn with one material; IDs over 255 use the wide field and its flag.
fn batch(first: u32, count: u16, material: u16) -> Vec<u8> {
    let mut batch = vec![0; 24];
    batch[12..16].copy_from_slice(&first.to_le_bytes());
    batch[16..18].copy_from_slice(&count.to_le_bytes());
    match u8::try_from(material) {
        Ok(narrow) => batch[23] = narrow,
        Err(_) => {
            batch[10..12].copy_from_slice(&material.to_le_bytes());
            batch[22] = 2;
        }
    }
    batch
}

/// Four corners of a square, `triangles` between them and the `batches` that draw them.
fn group(triangles: &[u16], batches: &[Vec<u8>]) -> Vec<u8> {
    let corners = [
        [0.0, 0.0, 5.0],
        [1.0, 0.0, 5.0],
        [1.0, 1.0, 5.0],
        [0.0, 1.0, 5.0],
    ];
    let mut data = vec![0; GROUP_HEADER_BYTES];
    data.extend(chunk(b"MOVI", &indices(triangles)));
    data.extend(chunk(b"MOVT", &floats(corners.as_flattened())));
    data.extend(chunk(
        b"MOTV",
        &floats(&[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]),
    ));
    data.extend(chunk(b"MOBA", &batches.concat()));
    [chunk(b"MVER", &[17, 0, 0, 0]), chunk(b"MOGP", &data)].concat()
}

#[test]
fn a_building_lists_its_groups_and_textures() {
    let mut materials = vec![0; 2 * 64];
    materials[12..16].copy_from_slice(&127018u32.to_le_bytes());
    materials[64 + 8] = 1;
    materials[64 + 12..64 + 16].copy_from_slice(&1991516u32.to_le_bytes());
    let groups: Vec<u8> = [7385611u32, 7385613]
        .iter()
        .flat_map(|id| id.to_le_bytes())
        .collect();

    let read = building(&[chunk(b"MOMT", &materials), chunk(b"GFID", &groups)].concat()).unwrap();

    assert_eq!(read.groups, [7385611, 7385613]);
    let materials: Vec<_> = read
        .materials
        .iter()
        .map(|material| (material.texture, material.cut_out))
        .collect();
    assert_eq!(materials, [(127018, false), (1991516, true)]);
}

#[test]
fn a_group_gives_its_drawn_triangles_with_their_material() {
    let collision_only = [0, 1, 3];
    let file = group(
        &[[0, 1, 2], [0, 2, 3], collision_only].concat(),
        &[batch(0, 3, 7), batch(3, 3, 300)],
    );

    let triangles = group_triangles(&file).unwrap();

    let materials: Vec<_> = triangles.iter().map(|triangle| triangle.material).collect();
    assert_eq!(materials, [7, 300]);
    let last = triangles[1].corners[2];
    assert_eq!((last.at, last.uv), ([0.0, 1.0, 5.0], [0.0, 1.0]));
}

#[test]
fn a_group_whose_triangles_point_past_its_corners_is_an_error() {
    let file = group(&[0, 1, 9], &[batch(0, 3, 0)]);

    assert!(matches!(
        group_triangles(&file),
        Err(RaidMapError::Truncated)
    ));
}
