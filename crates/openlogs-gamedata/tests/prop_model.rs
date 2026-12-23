use openlogs_gamedata::{Look, prop_model};

const VERTEX_BYTES: usize = 48;
const HEADER_BYTES: usize = 152;

/// These files write their chunk names the way they read.
fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [name, &(data.len() as u32).to_le_bytes()[..], data].concat()
}

fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

fn array(count: usize, at: usize) -> Vec<u8> {
    [count as u32, at as u32]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

const CUT_OUT: u16 = 1;
const BLEND: u16 = 2;

/// A triangle at height 2 with one two-sided material that shows with the given strength.
fn model(blend: u16, strength: f32) -> Vec<u8> {
    let mut data = vec![0; HEADER_BYTES];
    let vertices_at = data.len();
    for [x, y] in [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
        let mut vertex = [0; VERTEX_BYTES];
        for (at, part) in [(0, x), (4, y), (8, 2.0), (28, 1.0), (32, x), (36, y)] {
            put(&mut vertex, at, &part.to_le_bytes());
        }
        data.extend(vertex);
    }
    let materials_at = data.len();
    data.extend(shorts(&[4, blend]));
    let lookup_at = data.len();
    data.extend(shorts(&[1]));
    let weight_lookup_at = data.len();
    data.extend(shorts(&[0]));
    let strength_at = data.len();
    data.extend(shorts(&[(strength * 32767.0) as u16]));
    let keys_at = data.len();
    data.extend(array(1, strength_at));
    let weights_at = data.len();
    data.extend([0; 12]);
    data.extend(array(1, keys_at));
    put(&mut data, 60, &array(3, vertices_at));
    put(&mut data, 88, &array(1, weights_at));
    put(&mut data, 144, &array(1, weight_lookup_at));
    put(&mut data, 112, &array(1, materials_at));
    put(&mut data, 128, &array(1, lookup_at));
    let textures: Vec<u8> = [41u32, 42].iter().flat_map(|id| id.to_le_bytes()).collect();
    [
        chunk(b"MD21", &data),
        chunk(b"SFID", &900u32.to_le_bytes()),
        chunk(b"TXID", &textures),
    ]
    .concat()
}

/// The triangle, drawn by `batches` batches with `textures` textures each.
fn skin(batches: usize, textures: u16) -> Vec<u8> {
    let mut file = vec![0; 48];
    file[..4].copy_from_slice(b"SKIN");
    let lookup_at = file.len();
    file.extend(shorts(&[0, 1, 2]));
    let indices_at = file.len();
    file.extend(shorts(&[0, 1, 2]));
    let meshes_at = file.len();
    file.extend(shorts(&[0, 0, 0, 3, 0, 3]));
    file.resize(meshes_at + 48, 0);
    let batches_at = file.len();
    for _ in 0..batches {
        const NO_COLOR: u16 = u16::MAX;
        file.extend(shorts(&[0, 0, 0, 0, NO_COLOR, 0, 0, textures, 0, 0, 0, 0]));
    }
    for (index, (count, at)) in [(3, lookup_at), (3, indices_at), (0, 0), (1, meshes_at)]
        .into_iter()
        .chain([(batches, batches_at)])
        .enumerate()
    {
        put(&mut file, 4 + index * 8, &array(count, at));
    }
    file
}

#[test]
fn a_prop_lists_its_parts_with_their_textures() {
    let model = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    let parts = model.parts(&skin(1, 1)).unwrap();

    assert_eq!(model.skin, 900);
    let part = &parts[0];
    assert_eq!(
        (part.texture, part.look, part.two_sided),
        (42, Look::CutOut, true)
    );
    assert_eq!(part.places[1], [1.0, 0.0, 2.0]);
    assert_eq!(part.normals[1], [0.0, 0.0, 1.0]);
    assert_eq!(part.uvs[1], [1.0, 0.0]);
    assert_eq!(part.triangles, [[0, 1, 2]]);
}

#[test]
fn a_part_drawn_twice_is_listed_once() {
    let model = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    assert_eq!(model.parts(&skin(2, 1)).unwrap().len(), 1);
}

#[test]
fn a_faint_part_says_how_strongly_it_shows() {
    let faint = prop_model(&model(BLEND, 0.25)).unwrap();
    let hidden = prop_model(&model(BLEND, 0.0)).unwrap();

    let strength = faint.parts(&skin(1, 1)).unwrap()[0].strength;

    assert!((strength - 0.25).abs() < 0.001, "{strength}");
    assert!(hidden.parts(&skin(1, 1)).unwrap().is_empty());
}

#[test]
fn an_effect_shaped_by_a_second_texture_is_left_out() {
    let effect = prop_model(&model(BLEND, 1.0)).unwrap();
    let bark = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    assert!(effect.parts(&skin(1, 2)).unwrap().is_empty());
    assert_eq!(bark.parts(&skin(1, 2)).unwrap().len(), 1);
}
