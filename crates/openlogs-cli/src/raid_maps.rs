use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use openlogs_gamedata::{
    FOREVER_PRODUCT, FOREVER_RAIDS, HttpFetch, Paced, RaidMapTable, Retry, Retrying, download_file,
    download_map_table, latest_build, minimap_tiles, wdt_files,
};

use crate::minimap_tile::tile_jpeg;

/// wago.tools turns file downloads away (HTTP 429) after a few dozen quick ones.
const DOWNLOAD_GAP: Duration = Duration::from_secs(4);
const TABLE_FILE: &str = "maps.json";

/// Downloads the minimap tiles of the Forever raids into the files the app loads from
/// `raid-maps/`.
pub fn export(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    let fetch = Retrying {
        inner: Paced {
            inner: HttpFetch::for_bulk_data(),
            gap: DOWNLOAD_GAP,
        },
        retry: Retry::DOWNLOADS,
    };
    let build = latest_build(&fetch, FOREVER_PRODUCT)?;
    let map_table = download_map_table(&fetch, &build)?;

    fs::create_dir_all(out_dir)?;
    let table_path = out_dir.join(TABLE_FILE);
    match fs::remove_file(&table_path) {
        Err(err) if err.kind() != ErrorKind::NotFound => return Err(err.into()),
        _ => {}
    }
    let mut maps = BTreeMap::new();
    for (raid, wdt_file) in wdt_files(&map_table, FOREVER_RAIDS)? {
        let mut tiles = minimap_tiles(&download_file(&fetch, wdt_file, &build)?)?;
        let listed = tiles.len();
        let mut kept = 0;
        let mut flat = Vec::new();
        for tile in &tiles {
            let path = out_dir.join(format!("{}.jpg", tile.file));
            if path.exists() {
                kept += 1;
                continue;
            }
            match tile_jpeg(&download_file(&fetch, tile.file, &build)?)? {
                Some(jpeg) => {
                    // A half-written tile under its final name would count as already there.
                    let part = path.with_extension("part");
                    fs::write(&part, jpeg)?;
                    fs::rename(&part, &path)?;
                }
                None => flat.push(tile.file),
            }
        }
        tiles.retain(|tile| !flat.contains(&tile.file));
        println!(
            "Raid {raid}: {} of {listed} tiles show a map, {kept} of them already there",
            tiles.len()
        );
        maps.insert(raid, tiles);
    }
    // Written last: the app and the package upload take the maps only with their table.
    let table = RaidMapTable {
        build: build.clone(),
        maps,
    };
    fs::write(&table_path, table.to_json())?;
    println!(
        "Forever {build}: raid maps written to {}",
        out_dir.display()
    );
    Ok(())
}
