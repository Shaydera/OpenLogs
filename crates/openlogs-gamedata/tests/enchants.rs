//! Enchant names from a made-up `SpellItemEnchantment` export.

use openlogs_gamedata::{EnchantRow, EnchantTable};

fn table() -> EnchantTable {
    EnchantTable::from_csv(include_bytes!("fixtures/SpellItemEnchantment.csv")).unwrap()
}

fn row(id: u32, name: &str, tier: Option<u8>) -> EnchantRow {
    EnchantRow {
        id,
        name: name.to_string(),
        tier,
    }
}

#[test]
fn crafting_tier_tag_becomes_the_tier() {
    assert_eq!(
        table().get(101),
        Some(row(101, "Eyes of the Eagle", Some(2)))
    );
}

#[test]
fn unresolved_placeholders_are_dropped() {
    let table = table();
    assert_eq!(
        table.get(102),
        Some(row(102, "+Agility/Strength & +Stamina", Some(2)))
    );
    assert_eq!(table.get(106), Some(row(106, "+Agility", None)));
    assert_eq!(table.get(107), Some(row(107, "+Beast Slaying", None)));
    assert_eq!(table.get(108), Some(row(108, "Absorption", None)));
    assert_eq!(table.get(110), Some(row(110, "+Spirit", None)));
    assert_eq!(table.get(111), Some(row(111, "+Haste and +Speed", None)));
    assert_eq!(
        table.get(109),
        None,
        "nothing is left of a description reference"
    );
}

#[test]
fn plain_names_stay() {
    let table = table();
    assert_eq!(
        table.get(103),
        Some(row(103, "Thalassian Phoenix Oil", Some(3)))
    );
    assert_eq!(table.get(104), Some(row(104, "Glimmering Edge", None)));
}

#[test]
fn the_web_table_lists_named_enchants_with_tier_zero_for_none() {
    let json: serde_json::Value = serde_json::from_str(&table().to_json()).unwrap();

    assert_eq!(
        json,
        serde_json::json!({
            "ids": [101, 102, 103, 104, 106, 107, 108, 110, 111],
            "names": [
                "Eyes of the Eagle",
                "+Agility/Strength & +Stamina",
                "Thalassian Phoenix Oil",
                "Glimmering Edge",
                "+Agility",
                "+Beast Slaying",
                "Absorption",
                "+Spirit",
                "+Haste and +Speed",
            ],
            "tiers": [2, 2, 3, 0, 0, 0, 0, 0, 0],
        })
    );
}
