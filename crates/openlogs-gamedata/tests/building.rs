use openlogs_gamedata::{
    Building, Look, Mix, RaidMapError, building, group_triangles, walkable_triangles,
};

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
    group_with(triangles, batches, &[])
}

/// The same with `more` chunks after the usual ones.
fn group_with(triangles: &[u16], batches: &[Vec<u8>], more: &[Vec<u8>]) -> Vec<u8> {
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
    data.extend(more.concat());
    [chunk(b"MVER", &[17, 0, 0, 0]), chunk(b"MOGP", &data)].concat()
}

/// The same four bytes for each corner of the square.
fn per_corner(name: &[u8; 4], bytes: [u8; 4]) -> Vec<u8> {
    chunk(name, &bytes.repeat(4))
}

fn ids(files: &[u32]) -> Vec<u8> {
    files.iter().flat_map(|id| id.to_le_bytes()).collect()
}

/// A material entry with its fields at their place in it.
fn material(fields: &[(usize, u32)]) -> Vec<u8> {
    let mut entry = vec![0; 64];
    for (at, value) in fields {
        entry[at * 4..at * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    entry
}

/// A building of `groups` parts, whose files are `files`.
fn root(materials: &[Vec<u8>], groups: usize, files: &[u32], more: &[Vec<u8>]) -> Vec<u8> {
    [
        chunk(b"MOMT", &materials.concat()),
        chunk(b"MOGI", &vec![0; groups * 32]),
        chunk(b"GFID", &ids(files)),
        more.concat(),
    ]
    .concat()
}

fn files(building: &Building) -> Vec<u32> {
    building.parts.iter().map(|part| part.file).collect()
}

#[test]
fn a_building_lists_its_groups_and_textures() {
    let solid = material(&[(3, 127018)]);
    let leaves = material(&[(0, 4), (2, 1), (3, 1991516)]);
    let beam = material(&[(2, 3), (3, 1306321)]);

    let read = building(&root(&[solid, leaves, beam], 2, &[7385611, 7385613], &[])).unwrap();

    assert_eq!(files(&read), [7385611, 7385613]);
    let [solid, leaves, beam] = &read.materials[..] else {
        panic!("{:?}", read.materials);
    };
    assert_eq!(
        (&solid.layers[..], solid.mix, solid.look, solid.two_sided),
        (&[127018][..], Mix::Single, Look::Solid, false)
    );
    assert_eq!(
        (
            &leaves.layers[..],
            leaves.mix,
            leaves.look,
            leaves.two_sided
        ),
        (&[1991516][..], Mix::Single, Look::CutOut, true)
    );
    assert_eq!(beam.look, Look::Glow);
}

#[test]
fn only_newer_buildings_name_their_liquids() {
    let names_liquids = |flags: u8| {
        let mut header = vec![0; 64];
        header[60] = flags;
        let root = root(&[], 0, &[], &[chunk(b"MOHD", &header)]);
        building(&root).unwrap().names_liquids
    };

    assert!(names_liquids(0b1100));
    assert!(!names_liquids(0b1000));
}

#[test]
fn a_four_layer_material_lists_its_textures() {
    let mixed = material(&[(1, 23), (6, 1), (9, 2), (10, 3), (11, 4)]);

    let read = building(&root(&[mixed], 1, &[7], &[])).unwrap();

    assert_eq!(read.materials[0].layers, [1, 2, 3, 4]);
    assert_eq!(read.materials[0].mix, Mix::Weights);
}

#[test]
fn an_overlay_material_without_its_second_texture_shows_the_first() {
    let both = material(&[(1, 6), (3, 1), (6, 2)]);
    let first_only = material(&[(1, 6), (3, 1)]);

    let read = building(&root(&[both, first_only], 1, &[7], &[])).unwrap();

    let materials: Vec<_> = read
        .materials
        .iter()
        .map(|material| (&material.layers[..], material.mix))
        .collect();
    assert_eq!(
        materials,
        [(&[1, 2][..], Mix::Overlay), (&[1][..], Mix::Single)]
    );
}

#[test]
fn only_the_finest_level_is_read() {
    let read = building(&root(&[], 2, &[11, 12, 21, 22], &[])).unwrap();

    assert_eq!(files(&read), [11, 12]);
}

#[test]
fn a_prop_stands_where_the_building_puts_it() {
    let quarter = std::f32::consts::FRAC_1_SQRT_2;
    let index_with_flags: u32 = 1 | 0x0100_0000;
    let prop = [
        index_with_flags.to_le_bytes().to_vec(),
        floats(&[1.0, 2.0, 3.0]),
        floats(&[0.0, 0.0, quarter, quarter]),
        floats(&[2.0]),
        vec![0; 4],
    ]
    .concat();
    let set = |first: u32, count: u32| [vec![0; 20], ids(&[first, count, 0])].concat();
    let more = [
        chunk(b"MODI", &ids(&[500, 501])),
        chunk(b"MODD", &prop),
        chunk(b"MODS", &[set(0, 0), set(0, 1)].concat()),
    ];

    let read = building(&root(&[], 1, &[7], &more)).unwrap();

    assert_eq!(read.prop_sets, [0..0, 0..1]);
    assert_eq!(read.props[0].file, 501);
    let there = read.props[0].place.apply([1.0, 0.0, 0.0]);
    for (part, wanted) in there.into_iter().zip([1.0, 4.0, 3.0]) {
        assert!((part - wanted).abs() < 1e-5, "{there:?}");
    }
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
    assert_eq!((last.at, last.uvs[0]), ([0.0, 1.0, 5.0], [0.0, 1.0]));
}

/// Which of the square's halves one can walk on: the first is drawn, the second is not.
fn walkable(flags: &[u8]) -> Vec<[[f32; 3]; 3]> {
    let name = if flags.len() == 4 { b"MOPY" } else { b"MPY2" };
    let more = [chunk(name, flags)];
    walkable_triangles(&group_with(&[0, 1, 2, 0, 2, 3], &[batch(0, 3, 0)], &more)).unwrap()
}

#[test]
fn units_walk_on_unseen_surfaces_but_not_on_mere_details() {
    let (detail, collides, drawn) = (4, 8, 32);
    let first = [[0.0, 0.0, 5.0], [1.0, 0.0, 5.0], [1.0, 1.0, 5.0]];
    let second = [[0.0, 0.0, 5.0], [1.0, 1.0, 5.0], [0.0, 1.0, 5.0]];

    assert_eq!(walkable(&[drawn | detail, 0, 0, 0xFF]), [second]);
    assert_eq!(walkable(&[drawn, 0, detail, 0]), [first]);
    assert_eq!(walkable(&[drawn | detail, 0, collides, 0]), [second]);
}

#[test]
fn a_part_with_more_materials_names_them_in_two_bytes() {
    let detail = [36, 0, 0xFF, 0];
    let unseen = [0, 0, 0xFF, 0xFF];

    assert_eq!(walkable(&[detail, unseen].concat()).len(), 1);
}

#[test]
fn a_group_whose_triangles_point_past_its_corners_is_an_error() {
    let more = [chunk(b"MOPY", &[0, 0xFF])];
    let file = group_with(&[0, 1, 9], &[batch(0, 3, 0)], &more);

    assert!(matches!(
        group_triangles(&file),
        Err(RaidMapError::Truncated)
    ));
    assert!(matches!(
        walkable_triangles(&file),
        Err(RaidMapError::Truncated)
    ));
}

#[test]
fn a_part_without_colours_or_more_textures_is_read() {
    let triangles = group_triangles(&group(&[0, 1, 2], &[batch(0, 3, 0)])).unwrap();

    let corner = triangles[0].corners[1];
    assert_eq!(corner.color, [127, 127, 127, 255]);
    assert_eq!(corner.uvs, [[1.0, 0.0]; 4]);
    assert_eq!(corner.weights, [255, 0, 0, 0]);
}

#[test]
fn red_green_and_blue_weigh_the_first_layers_and_the_last_gets_the_rest() {
    let blue_green_red_unused = [10, 20, 127, 77];
    let more = [per_corner(b"MOC2", blue_green_red_unused)];

    let triangles = group_triangles(&group_with(&[0, 1, 2], &[batch(0, 3, 0)], &more)).unwrap();

    assert_eq!(triangles[0].corners[0].weights, [127, 20, 10, 98]);
}

#[test]
fn an_overlay_takes_its_strength_from_the_second_colour_set() {
    let more = [
        per_corner(b"MOCV", [30, 20, 10, 200]),
        per_corner(b"MOCV", [0, 0, 0, 40]),
    ];

    let triangles = group_triangles(&group_with(&[0, 1, 2], &[batch(0, 3, 0)], &more)).unwrap();

    assert_eq!(triangles[0].corners[0].color, [10, 20, 30, 40]);
}

#[test]
fn a_part_with_only_the_second_colour_set_is_plainly_coloured() {
    const HAS_SECOND_SET: u32 = 0x0100_0000;
    let more = [per_corner(b"MOCV", [0, 0, 0, 40])];
    let mut file = group_with(&[0, 1, 2], &[batch(0, 3, 0)], &more);
    let version_chunk = 12;
    let flags_at = version_chunk + 8 + 8;
    file[flags_at..flags_at + 4].copy_from_slice(&HAS_SECOND_SET.to_le_bytes());

    let triangles = group_triangles(&file).unwrap();

    assert_eq!(triangles[0].corners[0].color, [127, 127, 127, 40]);
}

#[test]
fn a_big_part_has_wide_indices() {
    let wide: Vec<u8> = [0u32, 1, 2]
        .iter()
        .flat_map(|at| at.to_le_bytes())
        .collect();
    let mut data = vec![0; GROUP_HEADER_BYTES];
    data.extend(chunk(b"MOVX", &wide));
    data.extend(chunk(b"MOVT", &floats(&[0.0; 9])));
    data.extend(chunk(b"MOTV", &floats(&[0.0; 6])));
    data.extend(chunk(b"MOBA", &batch(0, 3, 0)));

    assert_eq!(group_triangles(&chunk(b"MOGP", &data)).unwrap().len(), 1);
}
