use openlogs_gamedata::{LiquidKind, ground_liquids, group_liquid, liquid_kinds};

const GROUP_HEADER_BYTES: usize = 68;
const PIECE_HEADER_BYTES: usize = 128;
const PIECES: usize = 256;
const SQUARE_YD: f32 = 25.0 / 6.0;
const VENOM: u32 = 1294;

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk: Vec<u8> = name.iter().rev().copied().collect();
    chunk.extend((data.len() as u32).to_le_bytes());
    chunk.extend(data);
    chunk
}

fn assert_near(found: [f32; 3], wanted: [f32; 3]) {
    let apart = found.iter().zip(wanted).any(|(a, b)| (a - b).abs() > 0.01);
    assert!(!apart, "{found:?} is not {wanted:?}");
}

/// A building part with two squares of venom side by side from (10, 20) on, 5 and 6 yd high.
fn group(square_flags: [u8; 2]) -> Vec<u8> {
    let mut liquid: Vec<u8> = [3u32, 2, 2, 1]
        .iter()
        .flat_map(|count| count.to_le_bytes())
        .collect();
    liquid.extend([10.0f32, 20.0, 5.0].iter().flat_map(|at| at.to_le_bytes()));
    liquid.extend([0; 2]);
    for height in [5.0f32, 5.0, 6.0, 5.0, 5.0, 6.0] {
        liquid.extend([0; 4]);
        liquid.extend(height.to_le_bytes());
    }
    liquid.extend(square_flags);
    let mut data = vec![0; GROUP_HEADER_BYTES];
    data[52..56].copy_from_slice(&VENOM.to_le_bytes());
    data.extend(chunk(b"MLIQ", &liquid));
    chunk(b"MOGP", &data)
}

#[test]
fn a_part_holds_the_squares_of_its_liquid() {
    let liquid = group_liquid(&group([64, 64])).unwrap().unwrap();

    assert_eq!((liquid.kind, liquid.squares.len()), (VENOM, 2));
    let [first, _, opposite, _] = liquid.squares[1];
    assert_near(first, [10.0 + SQUARE_YD, 20.0, 5.0]);
    assert_near(opposite, [10.0 + 2.0 * SQUARE_YD, 20.0 + SQUARE_YD, 6.0]);
}

#[test]
fn a_square_without_liquid_is_left_out() {
    const DRY: u8 = 15;

    let liquid = group_liquid(&group([DRY, 64])).unwrap().unwrap();

    assert_eq!(liquid.squares.len(), 1);
    assert_near(liquid.squares[0][0], [10.0 + SQUARE_YD, 20.0, 5.0]);
}

/// A tile whose last piece, with its north-west corner at (200, 300), has liquid at 7 yd in two
/// of its squares: the second and third of the fourth row, or those `shown` names.
fn tile(shown: Option<u8>) -> Vec<u8> {
    let mut piece = vec![0; PIECE_HEADER_BYTES];
    for (at, part) in [(0x68, 200.0f32), (0x6C, 300.0)] {
        piece[at..at + 4].copy_from_slice(&part.to_le_bytes());
    }
    let entry_at = PIECES * 12;
    let shown_at = if shown.is_some() { entry_at + 24 } else { 0 };
    let mut water = vec![0; entry_at];
    let last = entry_at - 12;
    water[last..last + 4].copy_from_slice(&(entry_at as u32).to_le_bytes());
    water[last + 4..last + 8].copy_from_slice(&1u32.to_le_bytes());
    water.extend((VENOM as u16).to_le_bytes());
    water.extend([0; 2]);
    water.extend([7.0f32, 7.0].iter().flat_map(|height| height.to_le_bytes()));
    water.extend([1, 3, 2, 1]);
    water.extend((shown_at as u32).to_le_bytes());
    water.extend([0; 4]);
    water.extend(shown);
    let pieces = vec![0; PIECE_HEADER_BYTES];
    let mut file = chunk(b"MH2O", &water);
    for _ in 1..PIECES {
        file.extend(chunk(b"MCNK", &pieces));
    }
    file.extend(chunk(b"MCNK", &piece));
    file
}

#[test]
fn liquid_on_the_ground_lies_in_its_squares_of_the_piece() {
    let liquids = ground_liquids(&tile(None)).unwrap();

    assert_eq!((liquids.len(), liquids[0].kind), (1, VENOM));
    assert_eq!(liquids[0].squares.len(), 2);
    let [north_west, _, south_east, _] = liquids[0].squares[0];
    assert_near(
        north_west,
        [200.0 - 3.0 * SQUARE_YD, 300.0 - SQUARE_YD, 7.0],
    );
    assert_near(
        south_east,
        [200.0 - 4.0 * SQUARE_YD, 300.0 - 2.0 * SQUARE_YD, 7.0],
    );
}

#[test]
fn liquid_on_the_ground_can_leave_out_squares() {
    let only_the_second = 0b10;

    let liquids = ground_liquids(&tile(Some(only_the_second))).unwrap();

    assert_eq!(liquids[0].squares.len(), 1);
    assert_near(
        liquids[0].squares[0][0],
        [200.0 - 3.0 * SQUARE_YD, 300.0 - 2.0 * SQUARE_YD, 7.0],
    );
}

#[test]
fn a_liquid_has_its_colour_on_the_minimap_and_its_first_texture() {
    let kinds = "ID,Name,MinimapStaticCol\n1294,Venom,-9194729\n5,Bare,-1\n";
    let textures = "ID,FileDataID,OrderIndex,LiquidTypeID\n1,8,1,1294\n2,7,0,1294\n";

    let kinds = liquid_kinds(kinds.as_bytes(), textures.as_bytes()).unwrap();

    assert_eq!(
        kinds[&1294],
        LiquidKind {
            texture: Some(7),
            color: [115, 179, 23],
        }
    );
    assert_eq!(kinds[&5].texture, None);
}
