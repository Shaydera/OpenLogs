use openlogs_gamedata::{
    Place, TileFiles, map_building, placed_buildings, placed_props, tiles_around,
};

const TILE_ENTRY_BYTES: usize = 32;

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

fn shorts(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn ids(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// A building of file 7385605 where Hyjal Summit's files put The Rootspire, but at height 0.
fn building_entry(id: u32, [flags, set, scale]: [u16; 3]) -> Vec<u8> {
    [
        ids(&[7385605, id]),
        floats(&[12196.617, 0.0, 22117.217]),
        floats(&[0.0, 269.5, 0.0]),
        floats(&[12000.0, -200.0, 22000.0, 12300.0, 100.0, 22300.0]),
        shorts(&[flags, set, 0, scale]),
    ]
    .concat()
}

fn assert_near(place: [f32; 3], wanted: [f32; 3]) {
    for (part, wanted) in place.into_iter().zip(wanted) {
        assert!((part - wanted).abs() < 0.05, "{place:?}");
    }
}

#[test]
fn the_rootspire_stands_where_the_log_has_it() {
    let tile = chunk(b"MODF", &building_entry(1, [0, 0, 0]));

    let placed = placed_buildings(&[tile]).unwrap();

    let (sin, cos) = 89.5f32.to_radians().sin_cos();
    let origin = [-5050.55, 4870.05, 0.0];
    assert_near(placed[0].place.apply([0.0; 3]), origin);
    assert_near(
        placed[0].place.apply([10.0, 0.0, 0.0]),
        [origin[0] + 10.0 * cos, origin[1] + 10.0 * sin, 0.0],
    );
    assert_near(placed[0].min, [-5233.33, 4766.67, -200.0]);
    assert_near(placed[0].max, [-4933.33, 5066.67, 100.0]);
}

#[test]
fn the_only_building_of_a_map_stands_in_its_middle() {
    let entry = [
        ids(&[109474, u32::MAX]),
        floats(&[0.0; 3]),
        floats(&[0.0; 3]),
        floats(&[-26.0, -96.0, -63.0, 286.0, 50.0, 219.0]),
        shorts(&[8, 0, 0, 1024]),
    ]
    .concat();

    let placed = map_building(&chunk(b"MODF", &entry)).unwrap().unwrap();

    assert_eq!(placed.file, 109474);
    assert_near(
        placed.place.apply([20.0, 215.0, -86.0]),
        [-20.0, -215.0, -86.0],
    );
    assert_near(placed.min, [-219.0, -286.0, -96.0]);
    assert_near(placed.max, [63.0, 26.0, 50.0]);
}

#[test]
fn an_object_across_two_tiles_is_placed_once() {
    let entry = |id| building_entry(id, [0, 0, 0]);
    let first = chunk(b"MODF", &[entry(1), entry(2)].concat());
    let second = chunk(b"MODF", &entry(2));

    assert_eq!(placed_buildings(&[first, second]).unwrap().len(), 2);
}

#[test]
fn a_building_shows_its_own_prop_sets_besides_the_common_one() {
    const SETS_FROM_LIST: u16 = 0x80;
    let entries = [
        building_entry(1, [0, 0, 0]),
        building_entry(2, [0, 3, 0]),
        building_entry(3, [SETS_FROM_LIST, 1, 0]),
    ];
    let tile = [
        chunk(b"MODF", &entries.concat()),
        chunk(b"MWDS", &shorts(&[9, 4, 5])),
        chunk(b"MWDR", &ids(&[0, 0, 1, 2])),
    ]
    .concat();

    let sets: Vec<_> = placed_buildings(&[tile])
        .unwrap()
        .into_iter()
        .map(|placed| placed.prop_sets)
        .collect();

    assert_eq!(sets, [vec![0], vec![0, 3], vec![0, 4, 5]]);
}

#[test]
fn a_prop_is_scaled_as_its_entry_says() {
    let entry = [
        ids(&[500, 1]),
        floats(&[17066.666, 30.0, 17066.666]),
        floats(&[0.0, 270.0, 0.0]),
        shorts(&[2048, 0]),
    ]
    .concat();

    let placed = placed_props(&[chunk(b"MDDF", &entry)]).unwrap();

    assert_eq!(placed[0].file, 500);
    assert_near(placed[0].place.position(), [0.0, 0.0, 30.0]);
    assert_near(placed[0].place.apply([0.0, 0.0, 1.0]), [0.0, 0.0, 32.0]);
}

#[test]
fn finds_the_tiles_a_room_reaches_into() {
    let mut files = vec![0; 64 * 64 * TILE_ENTRY_BYTES];
    for row in [31, 32] {
        let at = (row * 64 + 31) * TILE_ENTRY_BYTES;
        let row = row as u32 * 10;
        files[at..at + 16].copy_from_slice(&ids(&[row, row + 1, row + 2, row + 3]));
    }
    let wdt = chunk(b"MAID", &files);

    let tiles = tiles_around(&wdt, [20.0, 100.0], 80.0).unwrap();

    let tile = |terrain| TileFiles {
        terrain,
        objects: terrain + 1,
        textures: terrain + 3,
    };
    assert_eq!(tiles, [tile(310), tile(320)]);
}

#[test]
fn a_turned_box_is_bounded_by_its_turned_corners() {
    let quarter_turn = Place([
        [0.0, -1.0, 0.0, 100.0],
        [1.0, 0.0, 0.0, 200.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);

    let bounds = quarter_turn.bounds_of([0.0, 0.0, 0.0], [10.0, 5.0, 1.0]);

    assert_eq!(bounds, ([95.0, 200.0, 0.0], [100.0, 210.0, 1.0]));
}
