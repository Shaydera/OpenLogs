//! Talent tree layouts from made-up wago.tools exports: a retail class with two specs and a
//! Forever class with three trees.

use openlogs_gamedata::{
    LayoutEntry, LayoutTree, NodeKind, RetailTraitCsvs, TalentLayout, TalentLayoutError,
    TalentLayouts, TalentTreeCsvs,
};

const CLASS: u32 = 90;
const GEARWRIGHT: u32 = 901;
const SPARKFIST: u32 = 902;
const TREE: u32 = 500;

macro_rules! retail {
    ($file:literal) => {
        include_bytes!(concat!("fixtures/talent_layouts/retail/", $file, ".csv"))
    };
}

macro_rules! forever {
    ($file:literal) => {
        include_bytes!(concat!("fixtures/talent_layouts/forever/", $file, ".csv"))
    };
}

fn retail_csvs() -> RetailTraitCsvs<'static> {
    RetailTraitCsvs {
        trait_node: retail!("TraitNode"),
        node_x_entry: retail!("TraitNodeXTraitNodeEntry"),
        node_entry: retail!("TraitNodeEntry"),
        definition: retail!("TraitDefinition"),
        trait_edge: retail!("TraitEdge"),
        trait_cond: retail!("TraitCond"),
        node_x_cond: retail!("TraitNodeXTraitCond"),
        group_x_node: retail!("TraitNodeGroupXTraitNode"),
        group_x_cond: retail!("TraitNodeGroupXTraitCond"),
        spec_set_member: retail!("SpecSetMember"),
        sub_tree: retail!("TraitSubTree"),
        skill_line_x_trait_tree: retail!("SkillLineXTraitTree"),
        chr_specialization: retail!("ChrSpecialization"),
        chr_classes: retail!("ChrClasses"),
        spell_name: retail!("SpellName"),
        spell_misc: retail!("SpellMisc"),
        manifest: retail!("ManifestInterfaceData"),
    }
}

fn retail(spec: u32) -> TalentLayout {
    TalentLayouts::retail_from_csv(&retail_csvs())
        .unwrap()
        .get(spec)
        .cloned()
        .unwrap()
}

type Placement = (u32, f64, f64);

fn shape(tree: &LayoutTree) -> (u32, &str, Vec<Placement>, Vec<(u32, u32)>) {
    let mut nodes: Vec<Placement> = tree
        .nodes
        .iter()
        .map(|node| (node.id, node.col, node.row))
        .collect();
    nodes.sort_by_key(|node| node.0);
    (tree.id, tree.name.as_str(), nodes, tree.edges.clone())
}

#[test]
fn spec_gated_nodes_in_the_class_area_stay_in_the_class_tree() {
    let layout = retail(GEARWRIGHT);

    assert_eq!(layout.trees.len(), 2);
    assert_eq!(
        shape(&layout.trees[0]),
        (
            CLASS,
            "Tinker",
            vec![(1, 0.0, 0.0), (2, 2.0, 0.0), (3, 1.0, 1.0)],
            vec![(1, 3)]
        )
    );
    assert_eq!(
        shape(&layout.trees[1]),
        (
            GEARWRIGHT,
            "Gearwright",
            vec![(5, 0.0, 0.0), (6, 2.0, 1.0)],
            vec![(5, 6)]
        )
    );
}

#[test]
fn each_spec_sees_only_its_own_spec_nodes() {
    let layout = retail(SPARKFIST);

    assert_eq!(
        shape(&layout.trees[0]),
        (
            CLASS,
            "Tinker",
            vec![(1, 0.0, 0.0), (2, 2.0, 0.0), (4, 1.0, 2.0)],
            vec![(2, 4)]
        )
    );
    assert_eq!(
        shape(&layout.trees[1]),
        (
            SPARKFIST,
            "Sparkfist",
            vec![(7, 0.0, 0.0), (8, 0.0, 1.0)],
            vec![(7, 8)]
        )
    );
}

#[test]
fn hero_trees_are_named_and_kept_apart() {
    let gearwright = retail(GEARWRIGHT);
    let sparkfist = retail(SPARKFIST);

    let hero: Vec<_> = gearwright.hero.iter().map(shape).collect();
    assert_eq!(
        hero,
        vec![
            (
                31,
                "Clockwork",
                vec![(9, 0.0, 0.0), (10, 1.0, 1.0)],
                vec![(9, 10)]
            ),
            (
                32,
                "Steamcore",
                vec![(12, 0.0, 0.0), (13, 1.0, 1.0)],
                vec![(12, 13)]
            ),
        ]
    );
    let hero: Vec<_> = sparkfist.hero.iter().map(shape).collect();
    assert_eq!(
        hero,
        vec![
            (
                31,
                "Clockwork",
                vec![(10, 1.0, 1.0), (11, 0.0, 0.0)],
                vec![(11, 10)]
            ),
            (33, "Brawler", vec![(14, 0.0, 0.0)], vec![]),
        ]
    );
}

#[test]
fn a_spec_layout_carries_its_choice_node_with_one_entry_per_offered_hero_tree() {
    let layouts = TalentLayouts::retail_from_csv(&retail_csvs()).unwrap();

    let json: serde_json::Value = serde_json::from_str(&layouts.to_json()).unwrap();

    assert_eq!(
        json["layouts"]["902"]["heroChoices"],
        serde_json::json!([
            { "node": 16, "entry": 153, "tree": 33 },
            { "node": 16, "entry": 154, "tree": 31 },
        ])
    );
    let gearwright: Vec<_> = layouts
        .get(GEARWRIGHT)
        .unwrap()
        .hero_choices
        .iter()
        .map(|choice| (choice.node, choice.entry, choice.tree))
        .collect();
    assert_eq!(gearwright, vec![(15, 151, 31), (15, 152, 32)]);
}

#[test]
fn entries_keep_their_order_and_prefer_the_definition_name_and_icon() {
    let layout = retail(SPARKFIST);
    let class = &layout.trees[0];
    let node = |id: u32| class.nodes.iter().find(|node| node.id == id).unwrap();
    let entry = |id: u32, name: &str, icon: Option<&str>, max_rank: u32| LayoutEntry {
        id,
        name: name.to_string(),
        icon: icon.map(str::to_string),
        max_rank,
    };

    assert_eq!(node(1).kind, NodeKind::Single);
    assert_eq!(
        node(1).entries,
        vec![entry(11, "Wrench Toss", Some("inv_wrench"), 2)]
    );
    assert_eq!(node(2).kind, NodeKind::Choice);
    assert_eq!(
        node(2).entries,
        vec![
            entry(21, "Bolt Burst", Some("spell_bolt_burst"), 1),
            entry(22, "Gear Spin", Some("inv_gear_spin"), 1),
        ]
    );
    assert_eq!(node(4).kind, NodeKind::Tiered);
    assert_eq!(
        node(4).entries,
        vec![
            entry(41, "Oil Can", None, 2),
            entry(42, "Oil Drum", None, 1)
        ]
    );
}

#[test]
fn a_tree_without_a_gap_fails_the_export() {
    let trait_node = b"ID,TraitTreeID,PosX,PosY,Type,Flags,TraitSubTreeID
1,500,1200,1200,0,0,0
2,500,2400,1200,2,0,0
3,500,1800,1800,0,0,0
4,500,1800,2400,1,0,0
5,500,3000,1200,0,0,0
6,500,3600,1800,0,0,0
7,500,3000,1200,0,0,0
8,500,3600,1800,0,0,0
";
    let err = TalentLayouts::retail_from_csv(&RetailTraitCsvs {
        trait_node,
        ..retail_csvs()
    })
    .err()
    .unwrap();

    assert!(
        matches!(err, TalentLayoutError::Unsplittable(TREE)),
        "got {err}"
    );
}

#[test]
fn an_offered_hero_tree_without_talents_fails_the_export() {
    let brawler_node = "14,";
    let trait_node: Vec<&str> = std::str::from_utf8(retail!("TraitNode"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with(brawler_node))
        .collect();
    let trait_node = trait_node.join("\n");
    let err = TalentLayouts::retail_from_csv(&RetailTraitCsvs {
        trait_node: trait_node.as_bytes(),
        ..retail_csvs()
    })
    .err()
    .unwrap();

    assert!(
        matches!(
            err,
            TalentLayoutError::EmptyHeroTree {
                spec: SPARKFIST,
                sub_tree: 33
            }
        ),
        "got {err}"
    );
}

#[test]
fn the_json_lists_each_icon_once() {
    let layouts = TalentLayouts::retail_from_csv(&retail_csvs()).unwrap();

    let json: serde_json::Value = serde_json::from_str(&layouts.to_json()).unwrap();

    let icon_names = json["iconNames"].as_array().unwrap();
    let wrench = &json["layouts"]["901"]["trees"][0]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == 1)
        .unwrap()["entries"][0];
    assert_eq!(wrench["name"], "Wrench Toss");
    assert_eq!(wrench["maxRank"], 2);
    assert_eq!(
        icon_names[wrench["icon"].as_u64().unwrap() as usize],
        "inv_wrench"
    );
    let wrenches = icon_names
        .iter()
        .filter(|name| *name == "inv_wrench")
        .count();
    assert_eq!(wrenches, 1);
}

#[test]
fn forever_class_has_three_named_trees_with_edges() {
    let layouts = TalentLayouts::forever_from_csv(&TalentTreeCsvs {
        trait_node: forever!("TraitNode"),
        node_x_entry: forever!("TraitNodeXTraitNodeEntry"),
        node_entry: forever!("TraitNodeEntry"),
        definition: forever!("TraitDefinition"),
        trait_edge: forever!("TraitEdge"),
        talent: forever!("Talent"),
        talent_tab: forever!("TalentTab"),
        skill_line_x_trait_tree: forever!("SkillLineXTraitTree"),
        chr_specialization: forever!("ChrSpecialization"),
        spell_name: forever!("SpellName"),
        spell_misc: forever!("SpellMisc"),
        manifest: forever!("ManifestInterfaceData"),
    })
    .unwrap();

    assert_eq!(layouts.len(), 1);
    let layout = layouts.get(5).unwrap();
    let trees: Vec<_> = layout.trees.iter().map(shape).collect();
    assert_eq!(
        trees,
        vec![
            (
                701,
                "Sprocket",
                vec![(1, 0.0, 0.0), (2, 1.0, 1.0)],
                vec![(1, 2)]
            ),
            (702, "Piston", vec![(3, 0.0, 0.0)], vec![]),
            (
                703,
                "Valve",
                vec![(4, 0.0, 0.0), (5, 1.0, 1.0)],
                vec![(4, 5)]
            ),
        ]
    );
    assert!(layout.hero.is_empty());
    let grease = &layout.trees[0].nodes[0];
    assert_eq!(
        grease.entries,
        vec![LayoutEntry {
            id: 11,
            name: "Grease".to_string(),
            icon: Some("inv_grease".to_string()),
            max_rank: 5,
        }]
    );
}
