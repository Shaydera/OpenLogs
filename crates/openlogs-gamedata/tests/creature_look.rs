use std::collections::BTreeMap;

use openlogs_gamedata::{CreatureLook, CreatureLookError, WornItem, creature_looks};

const DISPLAYS: &str = "\
ID,ModelID,CreatureModelScale,ExtendedDisplayInfoID,TextureVariationFileDataID_0,TextureVariationFileDataID_1,TextureVariationFileDataID_2
50,1,3,0,501,502,0
55,1,1,0,501,0,0
60,2,1,7,0,0,0
";
const BODY_PARTS: &str =
    "ID,GeosetIndex,GeosetValue,CreatureDisplayInfoID\n1,0,3,55\n2,2,0,55\n3,0,2,99\n";
const MODELS: &str = "ID,FileDataID,ModelScale\n1,9001,1.5\n2,9002,1\n";

/// The elf of display 60: hair 3, boots of kind 2, a helmet and two shoulders.
fn wardrobe(name: &str) -> &'static str {
    match name {
        "CreatureDisplayInfoExtra" => {
            "ID,DisplayRaceID,DisplaySexID,BakeMaterialResourcesID,HDBakeMaterialResourcesID\n7,4,1,0,80\n"
        }
        "CreatureDisplayInfoOption" => {
            "ChrCustomizationChoiceID,CreatureDisplayInfoExtraID\n300,7\n301,7\n999,8\n"
        }
        "ChrCustomizationElement" => {
            "ChrCustomizationChoiceID,RelatedChrCustomizationChoiceID,ChrCustomizationGeosetID,ChrCustomizationMaterialID\n\
             300,0,40,0\n300,301,0,41\n300,555,0,42\n999,0,43,0\n"
        }
        "ChrCustomizationGeoset" => "ID,GeosetType,GeosetID\n40,0,3\n43,0,9\n",
        "ChrCustomizationMaterial" => {
            "ID,ChrModelTextureTargetID,MaterialResourcesID\n41,10,81\n42,10,82\n"
        }
        "TextureFileData" => {
            "FileDataID,UsageType,MaterialResourcesID\n8080,0,80\n8181,0,81\n8282,0,82\n8383,0,83\n8484,0,84\n"
        }
        "NPCModelItemSlotDisplayInfo" => {
            "ItemDisplayInfoID,ItemSlot,NpcModelID\n70,0,7\n71,1,7\n72,6,7\n"
        }
        "ItemDisplayInfo" => {
            "ID,ModelResourcesID_0,ModelResourcesID_1,ModelMaterialResourcesID_0,ModelMaterialResourcesID_1,GeosetGroup_0,GeosetGroup_1,GeosetGroup_2,GeosetGroup_3\n\
             70,20,0,83,0,0,0,0,0\n71,21,21,84,84,0,0,0,0\n72,0,0,0,0,2,0,0,0\n"
        }
        "ModelFileData" => "FileDataID,ModelResourcesID\n600,20\n601,20\n602,20\n610,21\n611,21\n",
        "ComponentModelFileData" => {
            "ID,GenderIndex,RaceID,PositionIndex\n600,1,1,-1\n601,0,4,-1\n602,1,4,-1\n610,2,0,1\n611,2,0,0\n"
        }
        _ => panic!("{name} is not needed"),
    }
}

fn table(name: &str) -> Result<Vec<u8>, CreatureLookError> {
    let csv = match name {
        "CreatureDisplayInfo" => DISPLAYS,
        "CreatureModelData" => MODELS,
        "CreatureDisplayInfoGeosetData" => BODY_PARTS,
        _ => wardrobe(name),
    };
    Ok(csv.as_bytes().to_vec())
}

fn look(display: u32) -> CreatureLook {
    creature_looks(&[display], table)
        .unwrap()
        .remove(&display)
        .unwrap()
}

#[test]
fn a_plain_creature_has_its_own_textures() {
    let look = look(50);

    assert_eq!((look.model, look.scale), (9001, 4.5));
    assert_eq!(look.textures, BTreeMap::from([(11, 501), (12, 502)]));
    assert!(look.worn.is_empty());
    assert_eq!(
        [0, 101, 102, 1501].map(|part| look.shows(part)),
        [true, true, false, true]
    );
}

#[test]
fn a_plain_creature_has_the_body_parts_its_display_picks() {
    let look = look(55);

    let shown = [0, 101, 103, 201, 202, 301].map(|part| look.shows(part));
    assert_eq!(shown, [true, false, true, true, false, false]);
}

#[test]
fn an_elf_wears_what_its_display_says() {
    let look = look(60);

    assert_eq!(
        look.textures,
        BTreeMap::from([(1, 8080), (6, 8181)]),
        "the skin, and the hair colour that goes with the chosen hair"
    );
    let (bare_feet, boots) = (501, 503);
    let (ears, sleeves) = (702, 801);
    assert_eq!(
        [0, 1, 3, bare_feet, boots, ears, sleeves, 1700, 1701].map(|part| look.shows(part)),
        [true, false, true, false, true, true, true, true, false]
    );
    assert_eq!(
        look.worn,
        [(602, 8383, 11), (611, 8484, 6), (610, 8484, 5)].map(|(model, texture, attachment)| {
            WornItem {
                model,
                texture,
                attachment,
            }
        })
    );
}

#[test]
fn an_unknown_display_is_an_error() {
    assert!(matches!(
        creature_looks(&[51], table),
        Err(CreatureLookError::UnknownDisplay(51))
    ));
}
