//! Hits the real services. `cargo test -p openlogs-gamedata --test online -- --ignored`

use openlogs_gamedata::{
    FOREVER_PRODUCT, HttpFetch, RETAIL_PRODUCT, download_dungeons, download_forever_tables,
    download_map_art, download_retail_tables, download_spell_classes, latest_build,
};

#[test]
#[ignore = "needs network access to wago.tools"]
fn wago_tools_provides_every_table() {
    let fetch = HttpFetch::for_bulk_data();
    let build = latest_build(&fetch, RETAIL_PRODUCT).unwrap();
    let retail = download_retail_tables(&fetch, &build).unwrap();
    let spells = &retail.spells;
    assert!(
        spells.icons.len() > 100_000,
        "got {} spells",
        spells.icons.len()
    );
    assert!(
        spells.icons.icon(44425).is_some(),
        "Arcane Barrage has an icon"
    );
    assert!(
        spells.channels.contains(5143),
        "Arcane Missiles is channelled"
    );
    let classes = download_spell_classes(&fetch, &build).unwrap();
    assert!(
        classes.class_spell_count() > 10_000,
        "got {} class spells",
        classes.class_spell_count()
    );
    assert!(classes.is_class_spell(133), "Fireball is a class spell");
    for (spell, name) in [
        (408, "Kidney Shot"),
        (118, "Polymorph"),
        (853, "Hammer of Justice"),
        (119381, "Leg Sweep"),
        (118699, "Fear"),
    ] {
        assert!(classes.is_crowd_control(spell), "{name} is crowd control");
    }
    assert!(
        !classes.is_crowd_control(133),
        "Fireball is no crowd control"
    );
    let dungeons = download_dungeons(&fetch, &build).unwrap();
    assert!(dungeons.len() > 80, "got {} keys", dungeons.len());
    let portraits = &retail.boss_portraits;
    assert!(portraits.len() > 1_000, "got {} portraits", portraits.len());
    assert!(portraits.portrait(3492).is_some(), "Ula'tek has a portrait");
    let map_art = download_map_art(&fetch, &build).unwrap();
    assert!(
        map_art.maps.len() > 1_000,
        "got {} maps",
        map_art.maps.len()
    );
    let vile_crypt = map_art.maps[&2608];
    assert_eq!(
        (vile_crypt.zone, vile_crypt.floor, vile_crypt.raid),
        (16915, Some(2), true)
    );
    let sszorak_room = map_art.maps[&2609];
    assert_eq!((sszorak_room.zone, sszorak_room.floor), (16915, Some(3)));
    assert_eq!(map_art.pins[&3420].ui_map_id, 2609, "Sszorak has a pin");
    let layouts = &retail.talent_layouts;
    let havoc = layouts.get(577).unwrap();
    let sizes: Vec<usize> = havoc.trees.iter().map(|tree| tree.nodes.len()).collect();
    assert_eq!(sizes, [42, 39], "class and spec tree of Havoc");
    let hero: Vec<&str> = havoc.hero.iter().map(|tree| tree.name.as_str()).collect();
    assert_eq!(hero, ["Fel-Scarred", "Aldrachi Reaver"]);
}

#[test]
#[ignore = "needs network access to wago.tools"]
fn wago_tools_provides_the_forever_tables() {
    let fetch = HttpFetch::for_bulk_data();
    let build = latest_build(&fetch, FOREVER_PRODUCT).unwrap();
    let tables = download_forever_tables(&fetch, &build).unwrap();
    assert!(tables.build.starts_with("1."), "got build {}", tables.build);
    assert!(
        tables.spells.icons.icon(5487).is_some(),
        "Bear Form has an icon"
    );
    assert_eq!(tables.talent_trees.len(), 27, "every class has three trees");
    let rogue = [
        (105722, 5),
        (105708, 3),
        (105715, 1),
        (105716, 2),
        (105720, 2),
        (105721, 3),
        (105724, 1),
        (105726, 2),
        (105727, 5),
        (105728, 1),
        (105730, 3),
        (105732, 2),
        (105736, 2),
        (105737, 3),
        (105738, 1),
        (105739, 3),
        (105740, 5),
        (105741, 2),
        (105759, 2),
        (108100, 1),
        (113635, 2),
    ];
    assert_eq!(
        tables
            .talent_trees
            .spec_of(rogue)
            .map(|tree| tree.name.as_str()),
        Some("Combat")
    );
    assert_eq!(tables.talent_trees.class_of_spec(1484), Some(11));
    let rogue_trees = &tables.talent_layouts.get(4).unwrap().trees;
    let names: Vec<&str> = rogue_trees.iter().map(|tree| tree.name.as_str()).collect();
    assert_eq!(names, ["Assassination", "Combat", "Subtlety"]);
    assert!(
        tables.classes.class_spell_count() > 1_000,
        "got {} class spells",
        tables.classes.class_spell_count()
    );
}
