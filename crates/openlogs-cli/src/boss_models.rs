//! Puts the listed bosses together from the game's files.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use openlogs_gamedata::{
    BossModel, CreatureLook, Fetch, creature_looks, creature_model, prop_model,
};

use crate::boss_file::Boss;
use crate::game_files::GameFiles;

/// The kind of texture an item's model leaves open.
const ITEM_TEXTURE: u32 = 2;

pub struct BuiltBoss {
    pub boss: Boss,
    /// Yards per yard of the model.
    pub scale: f32,
}

/// The displays of the `listed` bosses. One that cannot be built is an error: the list would
/// promise a boss the app never shows.
pub fn build_bosses(
    files: &GameFiles<impl Fetch>,
    listed: &[BossModel],
) -> Result<BTreeMap<u32, BuiltBoss>, Box<dyn Error>> {
    let displays: BTreeSet<u32> = listed.iter().map(|boss| boss.display).collect();
    let displays: Vec<u32> = displays.into_iter().collect();
    let looks = creature_looks(&displays, |name| -> Result<_, Box<dyn Error>> {
        Ok(files.table(name)?)
    })?;
    looks
        .into_iter()
        .map(|(display, look)| {
            let boss = build(files, &look).map_err(|err| format!("display {display}: {err}"))?;
            println!("Boss display {display} read");
            let scale = look.scale;
            Ok((display, BuiltBoss { boss, scale }))
        })
        .collect()
}

fn build(files: &GameFiles<impl Fetch>, look: &CreatureLook) -> Result<Boss, Box<dyn Error>> {
    let model = creature_model(&files.file(look.model)?)?;
    let skin = files.file(model.skin())?;
    let mut boss = Boss {
        parts: model.parts(&skin, &look.textures, |part| look.shows(part))?,
        bones: model.bones().to_vec(),
        clips: model.clips()?,
        loops: model.loops()?,
    };
    if boss.parts.is_empty() {
        return Err("no part of the model can be shown".into());
    }
    for item in &look.worn {
        let at = model
            .attachment(item.attachment)
            .ok_or_else(|| format!("no attachment point {}", item.attachment))?;
        let worn = prop_model(&files.file(item.model)?)?;
        let textures = BTreeMap::from([(ITEM_TEXTURE, item.texture)]);
        boss.wear(at, worn.parts_in(&files.file(worn.skin)?, &textures)?)?;
    }
    Ok(boss)
}
