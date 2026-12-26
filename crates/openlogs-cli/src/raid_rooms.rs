use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::io;
use std::path::Path;

use openlogs_gamedata::{
    BOSS_MODELS, Cover, FOREVER_PRODUCT, Fetch, Liquid, LiquidKind, PLAYER_MODELS, Place, Placed,
    PropPart, RAID_ROOMS, RETAIL_PRODUCT, RaidGame, RaidMapError, RaidRoom, Triangle, building,
    ground, ground_liquids, group_liquid, group_triangles, has_big_alpha, latest_build,
    map_building, placed_buildings, placed_props, prop_model, tiles_around, walkable_triangles,
    wdt_files,
};
use serde::Serialize;
use thiserror::Error;

use crate::figures::build_figures;
use crate::game_files::{GameFileError, GameFiles, slow_downloads, store};
use crate::out_dir::{Export, refuse_other_files};
use crate::room_file::RoomBuilder;
use crate::room_texture::{RoomTexture, room_texture};
use crate::texture::TextureError;

const INDEX_FILE: &str = "rooms.json";
const MB: usize = 1_000_000;
const MAX_ROOM_BYTES: usize = 7 * MB;
const MAX_ROOMS_BYTES: usize = 35 * MB;
const MAX_MODEL_BYTES: usize = 3 * MB / 2;
const MAX_MODELS_BYTES: usize = 16 * MB;
const TEXTURE_SIDES: [usize; 2] = [512, 256];
const SMALL_PROP_YD: f32 = 1.0;

#[derive(Serialize)]
struct RoomIndex {
    builds: BTreeMap<&'static str, String>,
    /// Encounter ID → its room; encounters fought in the same room share a file.
    rooms: BTreeMap<u32, RoomEntry>,
    /// The textures that have a `-mask.jpg` beside their image.
    masks: BTreeSet<u32>,
    /// Creature ID → the model it is shown as.
    models: BTreeMap<u32, ModelEntry>,
    /// Class ID → the model its players are shown as.
    players: BTreeMap<u32, ModelEntry>,
}

#[derive(Serialize)]
struct ModelEntry {
    file: String,
    /// Yards per yard of the model.
    scale: f32,
}

#[derive(Clone, Serialize)]
struct RoomEntry {
    file: String,
    raid: u32,
    centre: [f32; 2],
    floor: f32,
    radius: f32,
}

#[derive(Debug, Error)]
enum LoadError {
    #[error(transparent)]
    File(#[from] GameFileError),
    #[error(transparent)]
    Model(#[from] RaidMapError),
    #[error(transparent)]
    Texture(#[from] TextureError),
}

/// Writes the files the 3D view loads from `raid-rooms/`: the boss rooms, the figures of
/// bosses and players, and the textures of both.
pub fn export(out_dir: &Path) -> Result<(), Box<dyn Error>> {
    refuse_other_files(out_dir, INDEX_FILE)?;
    let mut builds = BTreeMap::new();
    let mut rooms = Vec::new();
    let mut figures = BTreeMap::new();
    let mut textures = Textures::default();
    let mut opened = Vec::new();
    for (game, name, product) in [
        (RaidGame::Retail, "retail", RETAIL_PRODUCT),
        (RaidGame::Forever, "forever", FOREVER_PRODUCT),
    ] {
        let fetch = slow_downloads();
        let build = latest_build(&fetch, product)?;
        let files = GameFiles::open(fetch, build, store())?;
        builds.insert(name, files.build().to_string());
        opened.push((game, files));
    }
    for (game, files) in &opened {
        let wanted: Vec<&RaidRoom> = RAID_ROOMS
            .iter()
            .filter(|room| room.game == *game)
            .collect();
        let raids: BTreeSet<u32> = wanted.iter().map(|room| room.raid).collect();
        let raids: Vec<u32> = raids.into_iter().collect();
        let wdts = wdt_files(&files.map_table()?, &raids)?;
        let mut skipped = BTreeSet::new();
        let mut models = Models {
            files,
            props: BTreeMap::new(),
            liquid_kinds: files.liquid_kinds()?,
            liquids: BTreeMap::new(),
        };
        for room in wanted {
            let built = build_room(
                files,
                room,
                &files.file(wdts[&room.raid])?,
                &mut models,
                &mut skipped,
            )?;
            println!("Room {:?} read", room.encounters);
            for texture in built.textures().into_keys() {
                textures.add(texture, files, &mut skipped)?;
            }
            rooms.push((room, built));
        }
        println!("{} files skipped {skipped:?}", skipped.len());

        let mut displays: BTreeSet<u32> = BOSS_MODELS
            .iter()
            .filter(|boss| boss.game == *game)
            .map(|boss| boss.display)
            .collect();
        if *game == RaidGame::Retail {
            displays.extend(PLAYER_MODELS.iter().map(|player| player.display));
        }
        for (display, built) in build_figures(files, &displays)? {
            for texture in built.figure.textures().into_keys() {
                textures.add(texture, files, &mut skipped)?;
                if skipped.contains(&texture) {
                    return Err(format!("display {display} has no texture {texture}").into());
                }
            }
            figures.insert(display, built);
        }
    }

    let mut exported = BTreeMap::new();
    let mut used: BTreeMap<u32, bool> = BTreeMap::new();
    let mut index = RoomIndex {
        builds,
        rooms: BTreeMap::new(),
        masks: BTreeSet::new(),
        models: BTreeMap::new(),
        players: BTreeMap::new(),
    };
    for (room, built) in &mut rooms {
        let entry = RoomEntry {
            file: format!("{}.room", room.encounters[0]),
            raid: room.raid,
            centre: room.centre,
            floor: room.floor,
            radius: room.radius,
        };
        let missing = textures.missing(built);
        let bytes = room_file(built, &missing, MAX_ROOM_BYTES)
            .map_err(|err| format!("room {:?}: {err}", room.encounters))?;
        println!("Room {:?}: {} kB", room.encounters, bytes.len() / 1000);
        exported.insert(entry.file.clone(), bytes);
        for (texture, needs_mask) in built.textures() {
            *used.entry(texture).or_default() |= needs_mask;
        }
        for &encounter in room.encounters {
            index.rooms.insert(encounter, entry.clone());
        }
    }
    let room_images = textures.within(&used, MAX_ROOMS_BYTES.saturating_sub(total(&exported)))?;

    let mut models = BTreeMap::new();
    let mut worn: BTreeMap<u32, bool> = BTreeMap::new();
    for (display, built) in &figures {
        let bytes = built
            .figure
            .finish()
            .map_err(|err| format!("display {display}: {err}"))?;
        println!("Display {display}: {} kB", bytes.len() / 1000);
        if bytes.len() > MAX_MODEL_BYTES {
            return Err(format!("display {display} is over {MAX_MODEL_BYTES} bytes").into());
        }
        models.insert(figure_file_name(*display), bytes);
        for (texture, needs_mask) in built.figure.textures() {
            let in_rooms = used.get(&texture).copied().unwrap_or(false);
            *worn.entry(texture).or_insert(in_rooms) |= needs_mask;
        }
    }
    let model_images = textures.images(&worn, TEXTURE_SIDES[0])?;
    let image_bytes: usize = model_images.iter().map(|image| image.jpeg.len()).sum();
    let model_bytes = total(&models) + image_bytes;
    println!("{} figures: {} kB", models.len(), model_bytes / 1000);
    if model_bytes > MAX_MODELS_BYTES {
        return Err(format!("the figures need {model_bytes} of {MAX_MODELS_BYTES} bytes").into());
    }
    let model_entry = |display: u32, scale: f32| ModelEntry {
        file: figure_file_name(display),
        scale: scale * figures[&display].scale,
    };
    for boss in BOSS_MODELS {
        let entry = model_entry(boss.display, boss.scale);
        index.models.insert(boss.creature, entry);
    }
    for player in PLAYER_MODELS {
        index
            .players
            .insert(player.class, model_entry(player.display, 1.0));
    }

    exported.append(&mut models);
    for image in room_images.into_iter().chain(model_images) {
        if image.is_mask {
            index.masks.insert(image.texture);
        }
        exported.insert(image.name(), image.jpeg);
    }
    let kilobytes = total(&exported) / 1000;
    let export = Export {
        files: exported,
        index: INDEX_FILE,
        index_bytes: serde_json::to_vec(&index)?,
    };
    export.write(out_dir)?;
    println!(
        "{} rooms and {} figures with {kilobytes} kB written to {}",
        rooms.len(),
        figures.len(),
        out_dir.display()
    );
    Ok(())
}

fn figure_file_name(display: u32) -> String {
    format!("{display}.model")
}

fn total(files: &BTreeMap<String, Vec<u8>>) -> usize {
    files.values().map(Vec::len).sum()
}

fn build_room(
    files: &GameFiles<impl Fetch>,
    room: &RaidRoom,
    wdt: &[u8],
    models: &mut Models<impl Fetch>,
    skipped: &mut BTreeSet<u32>,
) -> Result<RoomBuilder, Box<dyn Error>> {
    let tiles = tiles_around(wdt, room.centre, room.radius)?;
    let only_building = map_building(wdt)?;
    if tiles.is_empty() && only_building.is_none() {
        return Err("the map has nothing at the room's centre".into());
    }
    if !tiles.is_empty() && !has_big_alpha(wdt)? {
        return Err("the map stores its ground textures in an unknown way".into());
    }
    let objects = tiles
        .iter()
        .map(|tile| files.file(tile.objects))
        .collect::<Result<Vec<_>, _>>()?;

    let mut built = RoomBuilder::new(room.centre, room.floor, room.radius);
    let mut liquids = Vec::new();
    let mut props: BTreeMap<u32, Vec<Place>> = BTreeMap::new();
    for prop in placed_props(&objects)? {
        props.entry(prop.file).or_default().push(prop.place);
    }
    let buildings: Vec<Placed> = placed_buildings(&objects)?
        .into_iter()
        .chain(only_building)
        .collect();
    if let Some(cover) = room.cover {
        let parts = models
            .parts(cover.prop, skipped)?
            .ok_or("the room's cover cannot be shown")?;
        built.add_floor_prop(parts, &cover_place(cover, &buildings)?);
    }
    for placed in buildings {
        if built.reaches(placed.min, placed.max) {
            liquids.extend(add_building(files, &placed, &mut built, &mut props)?);
        }
    }
    for tile in tiles {
        let terrain = files.file(tile.terrain)?;
        for piece in ground(&terrain, &files.file(tile.textures)?)? {
            built.add_ground(&piece);
        }
        liquids.extend(ground_liquids(&terrain)?);
    }
    for mut liquid in liquids {
        liquid
            .squares
            .retain(|square| square.iter().any(|&corner| built.reaches(corner, corner)));
        if !liquid.squares.is_empty()
            && let Some(kind) = models.liquid(liquid.kind, skipped)?
        {
            built.add_liquid(&liquid.squares, &kind);
        }
    }
    for (file, places) in props {
        let inside = |place: &Place| built.reaches(place.position(), place.position());
        if places.iter().any(inside)
            && let Some(parts) = models.parts(file, skipped)?
        {
            built.add_props(parts, &places);
        }
    }
    Ok(built)
}

fn cover_place(cover: Cover, buildings: &[Placed]) -> Result<Place, String> {
    buildings
        .iter()
        .find(|placed| placed.file == cover.building)
        .map(|placed| placed.place)
        .ok_or_else(|| format!("building {} to cover does not stand there", cover.building))
}

/// Adds a building's surfaces and `props`, and returns its liquids.
fn add_building(
    files: &GameFiles<impl Fetch>,
    placed: &Placed,
    built: &mut RoomBuilder,
    props: &mut BTreeMap<u32, Vec<Place>>,
) -> Result<Vec<Liquid>, LoadError> {
    let model = building(&files.file(placed.file)?)?;
    let mut liquids = Vec::new();
    for part in &model.parts {
        let (min, max) = placed.place.bounds_of(part.min, part.max);
        if !built.reaches(min, max) {
            continue;
        }
        let group = files.file(part.file)?;
        if model.names_liquids
            && let Some(mut liquid) = group_liquid(&group)?
        {
            for corner in liquid.squares.as_flattened_mut() {
                *corner = placed.place.apply(*corner);
            }
            liquids.push(liquid);
        }
        let triangles: Vec<Triangle> = group_triangles(&group)?
            .iter()
            .map(|triangle| triangle.placed(&placed.place))
            .collect();
        built.add_triangles(&triangles, &model.materials);
        let walkable: Vec<[[f32; 3]; 3]> = walkable_triangles(&group)?
            .iter()
            .map(|triangle| triangle.map(|corner| placed.place.apply(corner)))
            .collect();
        built.add_floor(&walkable);
    }
    let shown = placed
        .prop_sets
        .iter()
        .filter_map(|&set| model.props.get(model.prop_sets.get(set)?.clone()));
    for prop in shown.flatten() {
        let place = placed.place.of(&prop.place);
        props.entry(prop.file).or_default().push(place);
    }
    Ok(liquids)
}

/// What the rooms of a game share.
struct Models<'a, F> {
    files: &'a GameFiles<F>,
    /// Each prop is read once; `None` for one that cannot be shown.
    props: BTreeMap<u32, Option<Vec<PropPart>>>,
    liquid_kinds: BTreeMap<u32, LiquidKind>,
    /// How the liquids met so far look; `None` for an unknown one.
    liquids: BTreeMap<u32, Option<LiquidKind>>,
}

impl<F: Fetch> Models<'_, F> {
    fn liquid(
        &mut self,
        kind: u32,
        skipped: &mut BTreeSet<u32>,
    ) -> Result<Option<LiquidKind>, LoadError> {
        if let Some(&look) = self.liquids.get(&kind) {
            return Ok(look);
        }
        let look = match self.liquid_kinds.get(&kind) {
            Some(liquid) => Some(LiquidKind {
                texture: self.liquid_texture(liquid, skipped)?,
                ..*liquid
            }),
            None => {
                println!("Liquid {kind} is unknown and left out");
                None
            }
        };
        self.liquids.insert(kind, look);
        Ok(look)
    }

    /// The textures of some waters are only their foam and leave the rest to the game's lighting;
    /// these are shown in their colour instead.
    fn liquid_texture(
        &self,
        liquid: &LiquidKind,
        skipped: &mut BTreeSet<u32>,
    ) -> Result<Option<u32>, LoadError> {
        let Some(file) = liquid.texture else {
            return Ok(None);
        };
        let blp = self.files.file(file).map_err(LoadError::from);
        let is_opaque =
            blp.and_then(|blp| Ok(room_texture(&blp, TEXTURE_SIDES[0], true)?.mask.is_none()));
        Ok(or_skip(file, is_opaque, skipped)?
            .unwrap_or(false)
            .then_some(file))
    }

    fn parts(
        &mut self,
        file: u32,
        skipped: &mut BTreeSet<u32>,
    ) -> Result<Option<&[PropPart]>, LoadError> {
        if !self.props.contains_key(&file) {
            let parts = or_skip(file, read_prop(self.files, file), skipped)?;
            self.props.insert(file, parts);
        }
        Ok(self.props[&file].as_deref())
    }
}

fn read_prop(files: &GameFiles<impl Fetch>, file: u32) -> Result<Vec<PropPart>, LoadError> {
    let model = prop_model(&files.file(file)?)?;
    Ok(model.parts(&files.file(model.skin)?)?)
}

/// A room without one prop or texture is still a room, so a file that is missing or cannot be
/// read is named in `skipped`. A failed download is an error: a repeat may bring the file.
fn or_skip<T>(
    file: u32,
    loaded: Result<T, LoadError>,
    skipped: &mut BTreeSet<u32>,
) -> Result<Option<T>, LoadError> {
    match loaded {
        Ok(loaded) => Ok(Some(loaded)),
        Err(LoadError::File(err)) if !matches!(err, GameFileError::Missing(_)) => Err(err.into()),
        Err(err) => {
            println!("File {file} skipped: {err}");
            skipped.insert(file);
            Ok(None)
        }
    }
}

/// The game's texture files by their ID, which means the same in both games.
#[derive(Default)]
struct Textures(BTreeMap<u32, Vec<u8>>);

impl Textures {
    fn add(
        &mut self,
        file: u32,
        files: &GameFiles<impl Fetch>,
        skipped: &mut BTreeSet<u32>,
    ) -> Result<(), LoadError> {
        if !self.0.contains_key(&file) && !skipped.contains(&file) {
            let readable = files.file(file).map_err(LoadError::from).and_then(|blp| {
                room_texture(&blp, TEXTURE_SIDES[0], false)?;
                Ok(blp)
            });
            if let Some(blp) = or_skip(file, readable, skipped)? {
                self.0.insert(file, blp);
            }
        }
        Ok(())
    }

    fn missing(&self, room: &RoomBuilder) -> BTreeSet<u32> {
        let used = room.textures().into_keys();
        used.filter(|file| !self.0.contains_key(file)).collect()
    }

    /// The images of the `used` textures, which say whether they need a mask, as large as `limit` bytes allow.
    fn within(
        &self,
        used: &BTreeMap<u32, bool>,
        limit: usize,
    ) -> Result<Vec<TextureImage>, Box<dyn Error>> {
        let mut smallest = 0;
        for side in TEXTURE_SIDES {
            let images = self.images(used, side)?;
            smallest = images.iter().map(|image| image.jpeg.len()).sum();
            if smallest <= limit {
                println!("Textures up to {side} px: {} kB", smallest / 1000);
                return Ok(images);
            }
        }
        Err(format!("the textures need {smallest} of {limit} bytes").into())
    }

    fn images(
        &self,
        used: &BTreeMap<u32, bool>,
        max_side: usize,
    ) -> Result<Vec<TextureImage>, TextureError> {
        let mut images = Vec::new();
        for (&texture, &needs_mask) in used {
            let Some(blp) = self.0.get(&texture) else {
                continue;
            };
            let RoomTexture { color, mask } = room_texture(blp, max_side, needs_mask)?;
            for (image, is_mask) in [(Some(color), false), (mask, true)] {
                if let Some(image) = image {
                    images.push(TextureImage {
                        texture,
                        is_mask,
                        jpeg: image.jpeg()?,
                    });
                }
            }
        }
        Ok(images)
    }
}

struct TextureImage {
    texture: u32,
    is_mask: bool,
    jpeg: Vec<u8>,
}

impl TextureImage {
    fn name(&self) -> String {
        let suffix = if self.is_mask { "-mask" } else { "" };
        format!("{}{suffix}.jpg", self.texture)
    }
}

/// The room's file, without its small props if it is larger than `limit` with them.
fn room_file(
    room: &mut RoomBuilder,
    missing: &BTreeSet<u32>,
    limit: usize,
) -> Result<Vec<u8>, RoomFileError> {
    let whole = room.finish(missing)?;
    if whole.len() <= limit {
        return Ok(whole);
    }
    println!(
        "Over the limit with {} kB: props under {SMALL_PROP_YD} yd left out",
        whole.len() / 1000
    );
    room.drop_small_props(SMALL_PROP_YD);
    let smaller = room.finish(missing)?;
    if smaller.len() <= limit {
        return Ok(smaller);
    }
    Err(RoomFileError::TooLarge {
        bytes: smaller.len(),
        limit,
    })
}

#[derive(Debug, Error)]
enum RoomFileError {
    #[error("it needs {bytes} of {limit} bytes even without its small props")]
    TooLarge { bytes: usize, limit: usize },
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[cfg(test)]
mod tests {
    use openlogs_gamedata::{FetchError, Look};

    use super::*;

    /// A ball of `corners` triangles, about `size` yards wide.
    fn prop(size: f32, corners: u32) -> PropPart {
        let places: Vec<[f32; 3]> = (0..corners)
            .map(|index| {
                let angle = index as f32 * 2.4;
                [angle.sin(), angle.cos(), (angle * 1.7).sin()].map(|part| part * size / 2.0)
            })
            .collect();
        PropPart {
            texture: 8,
            look: Look::Solid,
            two_sided: false,
            strength: 1.0,
            normals: places.clone(),
            uvs: places.iter().map(|&[x, y, _]| [x, y]).collect(),
            triangles: (2..corners).map(|last| [0, last - 1, last]).collect(),
            places,
        }
    }

    fn room(props: &[PropPart]) -> RoomBuilder {
        let mut room = RoomBuilder::new([0.0; 2], 0.0, 80.0);
        for prop in props {
            room.add_props(std::slice::from_ref(prop), &[Place::ORIGIN]);
        }
        room
    }

    #[test]
    fn a_room_over_the_limit_drops_its_small_props_first() {
        let (pillar, pebble) = (prop(20.0, 100), prop(0.5, 2000));
        let none = BTreeSet::new();
        let without_pebble = room(std::slice::from_ref(&pillar)).finish(&none).unwrap();
        let limit = without_pebble.len();

        let file = room_file(&mut room(&[pillar.clone(), pebble]), &none, limit).unwrap();

        assert_eq!(file, without_pebble);
        assert!(matches!(
            room_file(&mut room(&[pillar]), &none, limit - 1),
            Err(RoomFileError::TooLarge { .. })
        ));
    }

    #[test]
    fn a_cover_stands_where_the_building_it_closes_does() {
        let shaft = Placed {
            file: 5,
            place: Place::moved([10.0, 20.0, 30.0]),
            prop_sets: vec![0],
            min: [0.0; 3],
            max: [40.0; 3],
        };
        let cover = |building| Cover { prop: 6, building };

        assert_eq!(
            cover_place(cover(5), std::slice::from_ref(&shaft)),
            Ok(shaft.place)
        );
        assert!(cover_place(cover(7), &[shaft]).is_err());
    }

    #[test]
    fn a_missing_file_is_skipped_but_a_failed_download_is_not() {
        let mut skipped = BTreeSet::new();
        let missing = Err::<(), _>(GameFileError::Missing(7).into());
        let unreadable = Err::<(), _>(TextureError::Format.into());
        let failed = Err::<(), _>(
            GameFileError::Fetch(FetchError::Status {
                url: String::new(),
                code: 500,
            })
            .into(),
        );

        assert!(or_skip(7, missing, &mut skipped).unwrap().is_none());
        assert!(or_skip(8, unreadable, &mut skipped).unwrap().is_none());
        assert!(or_skip(9, failed, &mut skipped).is_err());
        assert_eq!(skipped, BTreeSet::from([7, 8]));
    }
}
