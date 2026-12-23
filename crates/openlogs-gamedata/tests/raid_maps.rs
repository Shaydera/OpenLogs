use openlogs_gamedata::{RaidMapError, minimap_tiles, wdt_files};

const MAP_CSV: &[u8] = b"ID,Directory,MapName_lang,WdtFileDataID\n\
    230,BlackrockDepths,\"Blackrock Depths\",780172\n\
    2981,2981,\"Hyjal Summit\",7096265\n";
const GRID: usize = 64;

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk: Vec<u8> = name.iter().rev().copied().collect();
    chunk.extend((data.len() as u32).to_le_bytes());
    chunk.extend(data);
    chunk
}

/// A WDT whose tiles at `(column, row)` have the files `[root ADT, minimap]`.
fn wdt(tiles: &[(usize, usize, [u32; 2])]) -> Vec<u8> {
    let mut files = vec![0u8; GRID * GRID * 32];
    for &(col, row, [root, minimap]) in tiles {
        let at = (row * GRID + col) * 32;
        files[at..at + 4].copy_from_slice(&root.to_le_bytes());
        files[at + 28..at + 32].copy_from_slice(&minimap.to_le_bytes());
    }
    [chunk(b"MVER", &[18, 0, 0, 0]), chunk(b"MAID", &files)].concat()
}

#[test]
fn a_tile_lies_where_the_log_puts_the_fight() {
    let tiles = minimap_tiles(&wdt(&[(22, 41, [7272136, 7268900])])).unwrap();

    let [tile] = tiles[..] else {
        panic!("{tiles:?}")
    };
    assert_eq!(tile.file, 7268900);
    for (bound, yards) in [
        (tile.min_x, -5333.33),
        (tile.max_x, -4800.0),
        (tile.min_y, 4800.0),
        (tile.max_y, 5333.33),
    ] {
        assert!((bound - yards).abs() < 0.01, "{tile:?}");
    }
}

#[test]
fn skips_tiles_without_a_minimap() {
    let tiles = minimap_tiles(&wdt(&[(22, 41, [1, 0]), (23, 41, [2, 3])])).unwrap();

    assert_eq!(tiles.iter().map(|tile| tile.file).collect::<Vec<_>>(), [3]);
}

#[test]
fn a_map_without_tiles_is_an_error() {
    let building_only = chunk(b"MVER", &[18, 0, 0, 0]);
    assert!(matches!(
        minimap_tiles(&building_only),
        Err(RaidMapError::NoTiles)
    ));
}

#[test]
fn a_cut_off_file_is_an_error() {
    let whole = wdt(&[(22, 41, [1, 2])]);
    assert!(matches!(
        minimap_tiles(&whole[..whole.len() - 1]),
        Err(RaidMapError::Truncated)
    ));
}

#[test]
fn a_missing_raid_is_an_error() {
    assert_eq!(
        wdt_files(MAP_CSV, &[2981]).unwrap().into_iter().next(),
        Some((2981, 7096265))
    );
    assert!(matches!(
        wdt_files(MAP_CSV, &[2981, 3052]),
        Err(RaidMapError::UnknownRaid(3052))
    ));
}
