use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use openlogs_gamedata::{
    FOREVER_PRODUCT, FOREVER_RAIDS, FOREVER_ROOMS, Fetch, HttpFetch, MapTile, Paced, RaidMapTable,
    RaidRoom, Retry, Retrying, building, download_file, download_map_table, group_triangles,
    latest_build, minimap_tiles, wdt_files,
};

use crate::minimap_tile::tile_jpeg;
use crate::room_floor::{Surface, draw_floor, floor_triangles};
use crate::texture::read_texture;

/// wago.tools turns file downloads away (HTTP 429) after a few dozen quick ones.
const DOWNLOAD_GAP: Duration = Duration::from_secs(4);
const TABLE_FILE: &str = "maps.json";

/// Writes the files the app loads from `raid-maps/`: the minimap tiles of the Forever raids and
/// the floors of their rooms below the ground.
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
    let mut rooms = BTreeMap::new();
    for room in FOREVER_ROOMS {
        let floor = export_room(&fetch, room, &build, out_dir)?;
        println!(
            "Room floor {}: encounters {:?}",
            floor.file, room.encounters
        );
        rooms.extend(room.encounters.iter().map(|&encounter| (encounter, floor)));
    }
    let mut maps = BTreeMap::new();
    for (raid, wdt_file) in wdt_files(&map_table, FOREVER_RAIDS)? {
        let mut tiles = minimap_tiles(&download_file(&fetch, wdt_file, &build)?)?;
        let listed = tiles.len();
        let mut kept = 0;
        let mut flat = Vec::new();
        for tile in &tiles {
            let path = image_path(out_dir, tile.file);
            if path.exists() {
                kept += 1;
                continue;
            }
            match tile_jpeg(&download_file(&fetch, tile.file, &build)?)? {
                Some(jpeg) => write_image(&path, &jpeg)?,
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
        rooms,
    };
    fs::write(&table_path, table.to_json())?;
    println!(
        "Forever {build}: raid maps written to {}",
        out_dir.display()
    );
    Ok(())
}

fn image_path(out_dir: &Path, file: u32) -> PathBuf {
    out_dir.join(format!("{file}.jpg"))
}

/// A half-written image under its final name would count as already there in the next export.
fn write_image(path: &Path, jpeg: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, jpeg)?;
    fs::rename(&part, path)
}

fn export_room(
    fetch: &impl Fetch,
    room: &RaidRoom,
    build: &str,
    out_dir: &Path,
) -> Result<MapTile, Box<dyn Error>> {
    let model = building(&download_file(fetch, room.building, build)?)?;
    let group = *model
        .groups
        .get(room.group)
        .ok_or("the building has no such group")?;
    let triangles = group_triangles(&download_file(fetch, group, build)?)?;
    let triangles = floor_triangles(room, &triangles);
    let used: BTreeSet<usize> = triangles.iter().map(|triangle| triangle.material).collect();
    let mut surfaces = BTreeMap::new();
    for index in used {
        let material = model
            .materials
            .get(index)
            .ok_or("the building has no such material")?;
        let surface = Surface {
            sizes: read_texture(&download_file(fetch, material.texture, build)?)?,
            cut_out: material.cut_out,
        };
        surfaces.insert(index, surface);
    }
    let (tile, image) =
        draw_floor(room, group, &triangles, &surfaces).ok_or("the room has no floor")?;
    write_image(&image_path(out_dir, group), &image.jpeg()?)?;
    Ok(tile)
}
