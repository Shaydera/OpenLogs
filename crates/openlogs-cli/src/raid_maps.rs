use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::Path;

use openlogs_gamedata::{
    Corner, FOREVER_PRODUCT, FOREVER_RAIDS, Fetch, Look, MapFloor, MapTile, Mix, RAID_ROOMS,
    RaidMapTable, RaidRoom, Triangle, building, group_liquid, group_triangles, latest_build,
    minimap_tiles, placed_buildings, tiles_around, wdt_files,
};

use crate::game_files::{GameFiles, slow_downloads, store};
use crate::minimap_tile::tile_jpeg;
use crate::out_dir::{Export, refuse_other_files};
use crate::room_floor::{Surface, draw_floor, floor_triangles, water_triangles};
use crate::texture::{Image, read_texture};

const TABLE_FILE: &str = "maps.json";

/// Writes the files the app loads from `raid-maps/`: the minimap tiles of the Forever raids and
/// the floors of their rooms below the ground.
pub fn export(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    let fetch = slow_downloads();
    let build = latest_build(&fetch, FOREVER_PRODUCT)?;
    refuse_other_files(out_dir, TABLE_FILE)?;
    let files = GameFiles::open(fetch, build, store())?;
    let map_table = files.map_table()?;

    let mut images = BTreeMap::new();
    let (mut maps, mut rooms) = (BTreeMap::new(), BTreeMap::new());
    for (raid, wdt_file) in wdt_files(&map_table, FOREVER_RAIDS)? {
        let wdt = files.file(wdt_file)?;
        for room in RAID_ROOMS.iter().filter(|room| room.raid == raid) {
            if let Some(floor) = &room.map_floor {
                let (tile, image) = room_floor(&files, room, floor, &wdt)?;
                images.insert(image_name(tile.file), image.jpeg()?);
                println!("Room floor {}: encounters {:?}", tile.file, room.encounters);
                rooms.extend(room.encounters.iter().map(|&encounter| (encounter, tile)));
            }
        }
        let mut tiles = minimap_tiles(&wdt)?;
        let listed = tiles.len();
        let mut flat = Vec::new();
        for tile in &tiles {
            match tile_jpeg(&files.file(tile.file)?)? {
                Some(jpeg) => {
                    images.insert(image_name(tile.file), jpeg);
                }
                None => flat.push(tile.file),
            }
        }
        tiles.retain(|tile| !flat.contains(&tile.file));
        println!("Raid {raid}: {} of {listed} tiles show a map", tiles.len());
        maps.insert(raid, tiles);
    }
    let table = RaidMapTable {
        build: files.build().to_string(),
        maps,
        rooms,
    };
    let export = Export {
        files: images,
        index: TABLE_FILE,
        index_bytes: table.to_json().into(),
    };
    export.write(out_dir)?;
    println!(
        "Forever {}: raid maps written to {}",
        files.build(),
        out_dir.display()
    );
    Ok(())
}

fn image_name(file: u32) -> String {
    format!("{file}.jpg")
}

/// The floor of a room below the ground, of a big cave only the part around the room.
fn room_floor(
    files: &GameFiles<impl Fetch>,
    room: &RaidRoom,
    floor: &MapFloor,
    wdt: &[u8],
) -> Result<(MapTile, Image), Box<dyn Error>> {
    let objects = tiles_around(wdt, room.centre, room.radius)?
        .iter()
        .map(|tile| files.file(tile.objects))
        .collect::<Result<Vec<_>, _>>()?;
    let place = placed_buildings(&objects)?
        .into_iter()
        .find(|placed| placed.file == floor.building)
        .ok_or("the room's building does not stand there")?
        .place;
    let model = building(&files.file(floor.building)?)?;
    let part = model
        .parts
        .get(floor.part)
        .ok_or("the building has no such part")?
        .file;
    let group = files.file(part)?;
    let triangles: Vec<Triangle> = group_triangles(&group)?
        .iter()
        .map(|triangle| triangle.placed(&place))
        .collect();
    let shown = 2.0 * room.radius;
    let is_near =
        |corner: &Corner| (0..2).all(|axis| (corner.at[axis] - room.centre[axis]).abs() <= shown);
    let mut triangles = floor_triangles(floor.cut_at, &triangles);
    let mut surfaces = BTreeMap::new();
    if model.names_liquids
        && let Some(mut liquid) = group_liquid(&group)?
        && let Some(kind) = files.liquid_kinds()?.get(&liquid.kind)
    {
        for corner in liquid.squares.as_flattened_mut() {
            *corner = place.apply(*corner);
        }
        let water = model.materials.len();
        triangles.extend(water_triangles(&liquid.squares, water));
        let [red, green, blue] = kind.color;
        let color = Image {
            width: 1,
            height: 1,
            rgba: vec![red, green, blue, u8::MAX],
        };
        let surface = Surface {
            layers: vec![vec![color]],
            mix: Mix::Single,
            cut_out: false,
        };
        surfaces.insert(water, surface);
    }
    triangles.retain(|triangle| triangle.corners.iter().all(is_near));
    let used: BTreeSet<usize> = triangles.iter().map(|triangle| triangle.material).collect();
    for index in used {
        if surfaces.contains_key(&index) {
            continue;
        }
        let material = model
            .materials
            .get(index)
            .ok_or("the building has no such material")?;
        let mut layers = Vec::new();
        for &texture in &material.layers {
            layers.push(read_texture(&files.file(texture)?)?);
        }
        let surface = Surface {
            layers,
            mix: material.mix,
            cut_out: material.look == Look::CutOut,
        };
        surfaces.insert(index, surface);
    }
    draw_floor(floor.cut_at, part, &triangles, &surfaces)
        .ok_or_else(|| "the room has no floor".into())
}
