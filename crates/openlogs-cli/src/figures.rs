//! Puts the figures of the 3D view together from the game's files.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use openlogs_gamedata::{
    CreatureLook, Fetch, creature_looks, creature_model, prop_model, skeleton_file,
};

use crate::figure_file::Figure;
use crate::game_files::GameFiles;

/// The kind of texture an item's model leaves open.
const ITEM_TEXTURE: u32 = 2;

pub struct BuiltFigure {
    pub figure: Figure,
    /// Yards per yard of the model.
    pub scale: f32,
}

/// One that cannot be built is an error: the lists would promise a figure the app never shows.
pub fn build_figures(
    files: &GameFiles<impl Fetch>,
    displays: &BTreeSet<u32>,
) -> Result<BTreeMap<u32, BuiltFigure>, Box<dyn Error>> {
    let displays: Vec<u32> = displays.iter().copied().collect();
    let looks = creature_looks(&displays, |name| -> Result<_, Box<dyn Error>> {
        Ok(files.table(name)?)
    })?;
    looks
        .into_iter()
        .map(|(display, look)| {
            let figure = build(files, &look).map_err(|err| format!("display {display}: {err}"))?;
            println!("Display {display} read");
            let scale = look.scale;
            Ok((display, BuiltFigure { figure, scale }))
        })
        .collect()
}

fn build(files: &GameFiles<impl Fetch>, look: &CreatureLook) -> Result<Figure, Box<dyn Error>> {
    let body = files.file(look.model)?;
    let skeleton = skeleton_file(&body)?
        .map(|file| files.file(file))
        .transpose()?;
    let model = creature_model(&body, skeleton)?;
    let skin = files.file(model.skin())?;
    let mut figure = Figure {
        parts: model.parts(&skin, &look.textures, |part| look.shows(part))?,
        bones: model.bones().to_vec(),
        clips: model.clips()?,
        loops: model.loops()?,
    };
    if figure.parts.is_empty() {
        return Err("no part of the model can be shown".into());
    }
    for item in &look.worn {
        let at = model
            .attachment(item.attachment)
            .ok_or_else(|| format!("no attachment point {}", item.attachment))?;
        let worn = prop_model(&files.file(item.model)?)?;
        let textures = BTreeMap::from([(ITEM_TEXTURE, item.texture)]);
        figure.wear(at, worn.parts_in(&files.file(worn.skin)?, &textures)?)?;
    }
    Ok(figure)
}
