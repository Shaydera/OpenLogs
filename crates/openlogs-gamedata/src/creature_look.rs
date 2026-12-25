//! What a creature looks like: its model, textures and size, and for one built like a player its
//! hair, clothes and armour.

use std::collections::{BTreeMap, HashMap, HashSet};

use thiserror::Error;

use crate::csv_columns::{CsvReadError, MissingColumn, non_empty_texts, numbers, signed};

/// The kinds of texture a creature's model leaves open.
const VARIATIONS: [u32; 3] = [11, 12, 13];
const SKIN: u32 = 1;
const HAIR: u32 = 6;
const EYES: u32 = 19;
/// What `ChrCustomizationMaterial` calls the textures of hair and eyes.
const HAIR_TARGET: u32 = 10;
const EYES_TARGET: u32 = 25;

const HEAD_SLOT: u32 = 0;
const SHOULDER_SLOT: u32 = 1;
/// Slot, side of the item and attachment point of the armour that has its own model.
const WORN: [(u32, usize, u32); 3] = [
    (HEAD_SLOT, 0, 11),
    (SHOULDER_SLOT, 0, 6),
    (SHOULDER_SLOT, 1, 5),
];

/// The groups of body parts an item in a slot changes. Later slots cover earlier ones.
const CLOTHES: [(u32, &[u16]); 7] = [
    (2, &[8, 10]),
    (5, &[11, 9, 13]),
    (6, &[5, 20]),
    (8, &[4, 23]),
    (4, &[18]),
    (10, &[15]),
    (3, &[8, 10, 13, 22]),
];

const ANY_RACE: i64 = 0;
const ANY_SEX: i64 = 2;
const ANY_SIDE: i64 = -1;

#[derive(Debug, Error)]
pub enum CreatureLookError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
    #[error("the game has no creature display {0}")]
    UnknownDisplay(u32),
    #[error("the game has no clothes {0}")]
    UnknownClothes(u32),
    #[error("the item display {0} has no model or texture that fits its wearer")]
    NothingFits(u32),
}

impl From<CsvReadError> for CreatureLookError {
    fn from(error: CsvReadError) -> Self {
        error.into_table_error()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreatureLook {
    pub model: u32,
    /// Yards per yard of the model.
    pub scale: f32,
    /// Files of the textures the model leaves open, by their kind.
    pub textures: BTreeMap<u32, u32>,
    pub worn: Vec<WornItem>,
    /// The chosen part of each group.
    chosen: BTreeMap<u16, u16>,
    built_like_a_player: bool,
}

/// Armour with a model of its own, fixed to an attachment point of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WornItem {
    pub model: u32,
    pub texture: u32,
    pub attachment: u32,
}

impl CreatureLook {
    /// Whether the body part with this number is seen: hundreds name its group.
    pub fn shows(&self, part: u16) -> bool {
        let (group, choice) = (part / 100, part % 100);
        let unchosen = match group {
            7 if self.built_like_a_player => 2,
            17 | 35 | 38..=41 | 43 if self.built_like_a_player => 0,
            _ => 1,
        };
        part == 0 || choice == self.chosen.get(&group).copied().unwrap_or(unchosen)
    }
}

/// The looks of the `displays`, read from the game tables that `table` gets by name.
pub fn creature_looks<E: From<CreatureLookError>>(
    displays: &[u32],
    table: impl Fn(&str) -> Result<Vec<u8>, E>,
) -> Result<BTreeMap<u32, CreatureLook>, E> {
    let rows = Displays::read(
        &table("CreatureDisplayInfo")?,
        &table("CreatureModelData")?,
        &table("CreatureDisplayInfoGeosetData")?,
    )?;
    let mut wardrobe = None;
    let mut looks = BTreeMap::new();
    for &display in displays {
        let (mut look, extra) = rows
            .look(display)
            .ok_or(CreatureLookError::UnknownDisplay(display))?;
        if extra != 0 {
            let wardrobe = match &mut wardrobe {
                Some(wardrobe) => wardrobe,
                None => wardrobe.insert(Wardrobe::read(&table)?),
            };
            wardrobe.dress(&mut look, extra)?;
        }
        looks.insert(display, look);
    }
    Ok(looks)
}

struct Displays {
    /// Model, extra row and texture variations.
    rows: HashMap<u32, [u32; 5]>,
    scales: HashMap<u32, String>,
    files: HashMap<u32, u32>,
    model_scales: HashMap<u32, String>,
    /// The chosen part of each group.
    parts: HashMap<u32, BTreeMap<u16, u16>>,
}

impl Displays {
    fn read(displays: &[u8], models: &[u8], parts: &[u8]) -> Result<Self, CreatureLookError> {
        let columns = [
            "ID",
            "ModelID",
            "ExtendedDisplayInfoID",
            "TextureVariationFileDataID_0",
            "TextureVariationFileDataID_1",
            "TextureVariationFileDataID_2",
        ];
        let mut chosen: HashMap<u32, BTreeMap<u16, u16>> = HashMap::new();
        for [display, index, part] in numbers(
            parts,
            ["CreatureDisplayInfoID", "GeosetIndex", "GeosetValue"],
        )? {
            let groups = chosen.entry(display).or_default();
            groups.insert(index as u16 + 1, part as u16);
        }
        Ok(Self {
            rows: numbers(displays, columns)?
                .into_iter()
                .map(|[id, row @ ..]| (id, row))
                .collect(),
            scales: non_empty_texts(displays, "ID", "CreatureModelScale")?,
            files: numbers(models, ["ID", "FileDataID"])?
                .into_iter()
                .map(|[id, file]| (id, file))
                .collect(),
            model_scales: non_empty_texts(models, "ID", "ModelScale")?,
            parts: chosen,
        })
    }

    /// The look without clothes, and the row that describes them.
    fn look(&self, display: u32) -> Option<(CreatureLook, u32)> {
        let [model, extra, variations @ ..] = *self.rows.get(&display)?;
        let scale: f32 = self.scales.get(&display)?.parse().ok()?;
        let model_scale: f32 = self.model_scales.get(&model)?.parse().ok()?;
        let look = CreatureLook {
            model: *self.files.get(&model)?,
            scale: scale * model_scale,
            textures: VARIATIONS
                .into_iter()
                .zip(variations)
                .filter(|(_, file)| *file != 0)
                .collect(),
            worn: Vec::new(),
            chosen: self.parts.get(&display).cloned().unwrap_or_default(),
            built_like_a_player: false,
        };
        Some((look, extra))
    }
}

struct Item {
    models: [u32; 2],
    materials: [u32; 2],
    groups: [u32; 4],
}

/// The tables that dress a creature built like a player.
struct Wardrobe {
    /// Race, sex and the materials of the painted skin.
    extras: HashMap<u32, [u32; 4]>,
    choices: HashMap<u32, HashSet<u32>>,
    /// Choice, the choice it depends on, geoset and material.
    elements: Vec<[u32; 4]>,
    geosets: HashMap<u32, [u32; 2]>,
    materials: HashMap<u32, [u32; 2]>,
    textures: HashMap<u32, u32>,
    /// The item in each slot of a creature.
    clothes: HashMap<u32, HashMap<u32, u32>>,
    items: HashMap<u32, Item>,
    item_models: HashMap<u32, Vec<u32>>,
    /// Sex, race and side an item's model is made for.
    fits: HashMap<u32, [i64; 3]>,
}

impl Wardrobe {
    fn read<E: From<CreatureLookError>>(
        table: &impl Fn(&str) -> Result<Vec<u8>, E>,
    ) -> Result<Self, E> {
        let extras = rows(
            table,
            "CreatureDisplayInfoExtra",
            [
                "ID",
                "DisplayRaceID",
                "DisplaySexID",
                "BakeMaterialResourcesID",
                "HDBakeMaterialResourcesID",
            ],
        )?;
        let options = rows(
            table,
            "CreatureDisplayInfoOption",
            ["CreatureDisplayInfoExtraID", "ChrCustomizationChoiceID"],
        )?;
        let geosets = rows(
            table,
            "ChrCustomizationGeoset",
            ["ID", "GeosetType", "GeosetID"],
        )?;
        let materials = rows(
            table,
            "ChrCustomizationMaterial",
            ["ID", "ChrModelTextureTargetID", "MaterialResourcesID"],
        )?;
        let textures = rows(
            table,
            "TextureFileData",
            ["UsageType", "MaterialResourcesID", "FileDataID"],
        )?;
        let clothes = rows(
            table,
            "NPCModelItemSlotDisplayInfo",
            ["NpcModelID", "ItemSlot", "ItemDisplayInfoID"],
        )?;
        let items = rows(
            table,
            "ItemDisplayInfo",
            [
                "ID",
                "ModelResourcesID_0",
                "ModelResourcesID_1",
                "ModelMaterialResourcesID_0",
                "ModelMaterialResourcesID_1",
                "GeosetGroup_0",
                "GeosetGroup_1",
                "GeosetGroup_2",
                "GeosetGroup_3",
            ],
        )?;
        let item_models = rows(table, "ModelFileData", ["ModelResourcesID", "FileDataID"])?;
        let fits = signed(
            &table("ComponentModelFileData")?,
            ["ID", "GenderIndex", "RaceID", "PositionIndex"],
        )
        .map_err(CreatureLookError::from)?;

        let mut wardrobe = Self {
            extras: extras.into_iter().map(|[id, row @ ..]| (id, row)).collect(),
            choices: HashMap::new(),
            elements: rows(
                table,
                "ChrCustomizationElement",
                [
                    "ChrCustomizationChoiceID",
                    "RelatedChrCustomizationChoiceID",
                    "ChrCustomizationGeosetID",
                    "ChrCustomizationMaterialID",
                ],
            )?,
            geosets: geosets
                .into_iter()
                .map(|[id, row @ ..]| (id, row))
                .collect(),
            materials: materials
                .into_iter()
                .map(|[id, row @ ..]| (id, row))
                .collect(),
            textures: HashMap::new(),
            clothes: HashMap::new(),
            items: items
                .into_iter()
                .map(
                    |[id, right, left, right_material, left_material, groups @ ..]| {
                        let item = Item {
                            models: [right, left],
                            materials: [right_material, left_material],
                            groups,
                        };
                        (id, item)
                    },
                )
                .collect(),
            item_models: HashMap::new(),
            fits: fits
                .into_iter()
                .filter_map(|[file, fit @ ..]| Some((u32::try_from(file).ok()?, fit)))
                .collect(),
        };
        for [extra, choice] in options {
            wardrobe.choices.entry(extra).or_default().insert(choice);
        }
        for [usage, material, file] in textures {
            if usage == 0 {
                wardrobe.textures.entry(material).or_insert(file);
            }
        }
        for [extra, slot, item] in clothes {
            wardrobe
                .clothes
                .entry(extra)
                .or_default()
                .insert(slot, item);
        }
        for [model, file] in item_models {
            wardrobe.item_models.entry(model).or_default().push(file);
        }
        Ok(wardrobe)
    }

    fn dress(&self, look: &mut CreatureLook, extra: u32) -> Result<(), CreatureLookError> {
        let [race, sex, bake, sharp_bake] = *self
            .extras
            .get(&extra)
            .ok_or(CreatureLookError::UnknownClothes(extra))?;
        let mut parts = BTreeMap::new();
        let choices = self.choices.get(&extra);
        let chose = |choice: &u32| choices.is_some_and(|choices| choices.contains(choice));
        for [choice, related, geoset, material] in &self.elements {
            if !chose(choice) || (*related != 0 && !chose(related)) {
                continue;
            }
            if let Some(&[group, part]) = self.geosets.get(geoset) {
                parts.insert(group as u16, part as u16);
            }
            if let Some([target, material]) = self.materials.get(material)
                && let Some(kind) = open_texture(*target)
                && let Some(&file) = self.textures.get(material)
            {
                look.textures.insert(kind, file);
            }
        }
        let painted = [sharp_bake, bake];
        if let Some(&file) = painted.iter().find_map(|bake| self.textures.get(bake)) {
            look.textures.insert(SKIN, file);
        }

        let clothes = self.clothes.get(&extra);
        let item = |slot: u32| {
            let id = *clothes?.get(&slot)?;
            Some((id, self.items.get(&id)?))
        };
        for (slot, groups) in CLOTHES {
            let Some((_, item)) = item(slot) else {
                continue;
            };
            for (group, &change) in groups.iter().zip(&item.groups) {
                if change != 0 {
                    parts.insert(*group, change as u16 + 1);
                }
            }
        }
        look.chosen = parts;
        look.built_like_a_player = true;

        for (slot, side, attachment) in WORN {
            let Some((id, item)) = item(slot) else {
                continue;
            };
            if item.models[side] == 0 {
                continue;
            }
            let position = if slot == HEAD_SLOT {
                ANY_SIDE
            } else {
                side as i64
            };
            let models = self.item_models.get(&item.models[side]);
            let fitting = models.into_iter().flatten().find(|model| {
                self.fits.get(model).is_none_or(|&[for_sex, for_race, at]| {
                    [ANY_SEX, i64::from(sex)].contains(&for_sex)
                        && [ANY_RACE, i64::from(race)].contains(&for_race)
                        && [ANY_SIDE, position].contains(&at)
                })
            });
            look.worn.push(WornItem {
                model: *fitting.ok_or(CreatureLookError::NothingFits(id))?,
                texture: *self
                    .textures
                    .get(&item.materials[side])
                    .ok_or(CreatureLookError::NothingFits(id))?,
                attachment,
            });
        }
        Ok(())
    }
}

fn open_texture(target: u32) -> Option<u32> {
    match target {
        HAIR_TARGET => Some(HAIR),
        EYES_TARGET => Some(EYES),
        _ => None,
    }
}

fn rows<const N: usize, E: From<CreatureLookError>>(
    table: &impl Fn(&str) -> Result<Vec<u8>, E>,
    name: &str,
    columns: [&'static str; N],
) -> Result<Vec<[u32; N]>, E> {
    let read = numbers(&table(name)?, columns).map_err(CreatureLookError::from)?;
    Ok(read)
}
