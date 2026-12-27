//! Small made-up model files.

#![allow(dead_code)]

const VERTEX_BYTES: usize = 48;
const HEADER_BYTES: usize = 248;

/// These files write their chunk names the way they read.
pub fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [name, &(data.len() as u32).to_le_bytes()[..], data].concat()
}

pub fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

pub fn array(count: usize, at: usize) -> Vec<u8> {
    [count as u32, at as u32]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub fn shorts(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub const CUT_OUT: u16 = 1;
pub const BLEND: u16 = 2;

/// A triangle at height 2 with one two-sided material that shows with the given strength.
pub fn model(blend: u16, strength: f32) -> Vec<u8> {
    model_file(&model_data(blend, strength))
}

pub fn model_data(blend: u16, strength: f32) -> Vec<u8> {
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
    data
}

pub fn model_file(data: &[u8]) -> Vec<u8> {
    let textures: Vec<u8> = [41u32, 42].iter().flat_map(|id| id.to_le_bytes()).collect();
    [
        chunk(b"MD21", data),
        chunk(b"SFID", &900u32.to_le_bytes()),
        chunk(b"TXID", &textures),
    ]
    .concat()
}

/// The model `data` with its bones, movements and attachments in a file of their own: first the
/// model, then that file.
pub fn split_model(data: &[u8], bone_file: u32) -> [Vec<u8>; 2] {
    let with_lists = |lists: &[(usize, usize)]| {
        let mut block = data.to_vec();
        for &(at, from) in lists {
            block[at..at + 8].copy_from_slice(&data[from..from + 8]);
        }
        block
    };
    let mut body = data.to_vec();
    for at in [20, 28, 44, 240] {
        put(&mut body, at, &[0; 8]);
    }
    let model = [model_file(&body), chunk(b"SKID", &bone_file.to_le_bytes())];
    let bones = [
        chunk(b"SKL1", &[0; 16]),
        chunk(b"SKS1", &with_lists(&[(0, 20), (8, 28)])),
        chunk(b"SKB1", &with_lists(&[(0, 44)])),
        chunk(b"SKA1", &with_lists(&[(0, 240)])),
    ];
    [model.concat(), bones.concat()]
}

/// The triangle, drawn by `batches` batches with `textures` textures each.
pub fn skin(batches: usize, textures: u16) -> Vec<u8> {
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
