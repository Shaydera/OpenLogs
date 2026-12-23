use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use openlogs_gamedata::{
    FOREVER_PRODUCT, FOREVER_RAIDS, FOREVER_ROOMS, Fetch, MapTile, RaidMapTable, RaidRoom,
    building, group_triangles, latest_build, minimap_tiles, wdt_files,
};

use crate::game_files::{GameFiles, slow_downloads, store, write_whole};
use crate::minimap_tile::tile_jpeg;
use crate::room_floor::{Surface, draw_floor, floor_triangles};
use crate::texture::read_texture;

const TABLE_FILE: &str = "maps.json";

/// Writes the files the app loads from `raid-maps/`: the minimap tiles of the Forever raids and
/// the floors of their rooms below the ground.
pub fn export(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    let fetch = slow_downloads();
    let build = latest_build(&fetch, FOREVER_PRODUCT)?;
    let files = GameFiles::open(fetch, build, store())?;
    let map_table = files.map_table()?;

    fs::create_dir_all(out_dir)?;
    let table_path = out_dir.join(TABLE_FILE);
    match fs::remove_file(&table_path) {
        Err(err) if err.kind() != ErrorKind::NotFound => return Err(err.into()),
        _ => {}
    }
    let mut rooms = BTreeMap::new();
    for room in FOREVER_ROOMS {
        let floor = export_room(&files, room, out_dir)?;
        println!(
            "Room floor {}: encounters {:?}",
            floor.file, room.encounters
        );
        rooms.extend(room.encounters.iter().map(|&encounter| (encounter, floor)));
    }
    let mut maps = BTreeMap::new();
    for (raid, wdt_file) in wdt_files(&map_table, FOREVER_RAIDS)? {
        let mut tiles = minimap_tiles(&files.file(wdt_file)?)?;
        let listed = tiles.len();
        let mut flat = Vec::new();
        for tile in &tiles {
            match tile_jpeg(&files.file(tile.file)?)? {
                Some(jpeg) => write_whole(&image_path(out_dir, tile.file), &jpeg)?,
                None => flat.push(tile.file),
            }
        }
        tiles.retain(|tile| !flat.contains(&tile.file));
        println!("Raid {raid}: {} of {listed} tiles show a map", tiles.len());
        maps.insert(raid, tiles);
    }
    // Written last: the app and the package upload take the maps only with their table.
    let table = RaidMapTable {
        build: files.build().to_string(),
        maps,
        rooms,
    };
    fs::write(&table_path, table.to_json())?;
    println!(
        "Forever {}: raid maps written to {}",
        files.build(),
        out_dir.display()
    );
    Ok(())
}

fn image_path(out_dir: &Path, file: u32) -> PathBuf {
    out_dir.join(format!("{file}.jpg"))
}

fn export_room(
    files: &GameFiles<impl Fetch>,
    room: &RaidRoom,
    out_dir: &Path,
) -> Result<MapTile, Box<dyn Error>> {
    let model = building(&files.file(room.building)?)?;
    let group = *model
        .groups
        .get(room.group)
        .ok_or("the building has no such group")?;
    let triangles = group_triangles(&files.file(group)?)?;
    let triangles = floor_triangles(room, &triangles);
    let used: BTreeSet<usize> = triangles.iter().map(|triangle| triangle.material).collect();
    let mut surfaces = BTreeMap::new();
    for index in used {
        let material = model
            .materials
            .get(index)
            .ok_or("the building has no such material")?;
        let surface = Surface {
            sizes: read_texture(&files.file(material.texture)?)?,
            cut_out: material.cut_out,
        };
        surfaces.insert(index, surface);
    }
    let (tile, image) =
        draw_floor(room, group, &triangles, &surfaces).ok_or("the room has no floor")?;
    write_whole(&image_path(out_dir, group), &image.jpeg()?)?;
    Ok(tile)
}
