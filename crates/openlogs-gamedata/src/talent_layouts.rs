use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use thiserror::Error;

use crate::csv_columns::{CsvReadError, MissingColumn, non_empty_texts, numbers, signed};
use crate::icon_name::IconNames;
use crate::spell_icons::{SpellIconError, SpellIconTable, icon_or_file_id, read_icon_files};
use crate::talent_trees::{TalentTree, TalentTreeCsvs, TalentTrees, TalentTreesError};

const GRID_STEP: f64 = 600.0;
const VISIBLE_CONDITION: u32 = 1;
// A met condition with this flag shows its node whatever the node's other conditions say; the
// game marks the spec variants of one talent this way.
const SUFFICIENT_FLAG: u32 = 4;
// A retail class tree draws its class and its spec talents in two areas parted by an empty band
// several grid steps (600) wide; inside one area neighbouring columns sit at most a step and a
// half apart, so a largest gap below three steps would cut through an area.
const MIN_CLASS_SPEC_GAP: i64 = 1800;

#[derive(Debug, Error)]
pub enum TalentLayoutError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
    #[error("{0}")]
    Icons(#[from] SpellIconError),
    #[error("{0}")]
    Trees(#[from] TalentTreesError),
    #[error("the class and spec talents of trait tree {0} cannot be told apart")]
    Unsplittable(u32),
    #[error("spec {0} has talents in more than one class tree")]
    SpecInSeveralTrees(u32),
    #[error("spec {0} has no name or no named class")]
    UnknownSpec(u32),
    #[error("hero tree {0} has no name")]
    UnnamedHeroTree(u32),
    #[error("spec {spec} is offered hero tree {sub_tree} but sees none of its talents")]
    EmptyHeroTree { spec: u32, sub_tree: u32 },
    #[error("talent node {node} has the unknown type {kind}")]
    UnknownNodeType { node: u32, kind: i64 },
    #[error("no class tree has talents of spec {0}")]
    NoTree(u32),
}

impl From<CsvReadError> for TalentLayoutError {
    fn from(error: CsvReadError) -> Self {
        error.into_table_error()
    }
}

/// The wago.tools exports the retail talent layouts are read from.
pub struct RetailTraitCsvs<'a> {
    pub trait_node: &'a [u8],
    pub node_x_entry: &'a [u8],
    pub node_entry: &'a [u8],
    pub definition: &'a [u8],
    pub trait_edge: &'a [u8],
    pub trait_cond: &'a [u8],
    pub node_x_cond: &'a [u8],
    pub group_x_node: &'a [u8],
    pub group_x_cond: &'a [u8],
    pub spec_set_member: &'a [u8],
    pub sub_tree: &'a [u8],
    pub skill_line_x_trait_tree: &'a [u8],
    pub chr_specialization: &'a [u8],
    pub chr_classes: &'a [u8],
    pub spell_name: &'a [u8],
    pub spell_misc: &'a [u8],
    pub manifest: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Single,
    Tiered,
    Choice,
}

impl NodeKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Tiered => "tiered",
            Self::Choice => "choice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutEntry {
    pub id: u32,
    pub name: String,
    pub icon: Option<String>,
    pub max_rank: u32,
}

/// A talent node on the tree's grid: `col` and `row` count grid steps from the tree's leftmost
/// and topmost node.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutNode {
    pub id: u32,
    pub col: f64,
    pub row: f64,
    pub kind: NodeKind,
    pub entries: Vec<LayoutEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutTree {
    pub id: u32,
    pub name: String,
    pub nodes: Vec<LayoutNode>,
    pub edges: Vec<(u32, u32)>,
}

/// The side of a spec's hero choice node that picks hero tree `tree`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeroChoice {
    pub node: u32,
    pub entry: u32,
    pub tree: u32,
}

/// Retail: the class and the spec tree, and every hero tree the spec can pick with the choice
/// node sides that pick them. Forever: the class's three classic trees, no hero trees.
#[derive(Debug, Clone, PartialEq)]
pub struct TalentLayout {
    pub trees: Vec<LayoutTree>,
    pub hero: Vec<LayoutTree>,
    pub hero_choices: Vec<HeroChoice>,
}

/// Talent tree layouts by retail spec ID or by Forever class ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TalentLayouts {
    layouts: BTreeMap<u32, TalentLayout>,
}

struct TraitNode {
    id: u32,
    tree: u32,
    x: i64,
    y: i64,
    kind: i64,
    sub_tree: u32,
}

struct NodeCsvs<'a> {
    trait_node: &'a [u8],
    node_x_entry: &'a [u8],
    node_entry: &'a [u8],
    definition: &'a [u8],
    trait_edge: &'a [u8],
    spell_name: &'a [u8],
    spell_misc: &'a [u8],
    manifest: &'a [u8],
}

struct VisibleCondition {
    spec_set: u32,
    sufficient: bool,
}

struct SpecVisibility {
    node_conditions: HashMap<u32, Vec<VisibleCondition>>,
    set_members: HashMap<u32, HashSet<u32>>,
}

struct NamedNodes {
    nodes: Vec<TraitNode>,
    entries: HashMap<u32, Vec<LayoutEntry>>,
    edges: Vec<(u32, u32)>,
}

impl TalentLayouts {
    /// Keyed by spec ID. A spec sees a node of its class tree when a met sufficient visibility
    /// condition shows it, one naming the spec or one naming no spec; otherwise only when every
    /// spec condition of the node names the spec. The largest horizontal gap between the visible
    /// nodes parts the class tree from the spec tree; the hero trees are those the spec's hero
    /// choice node offers.
    pub fn retail_from_csv(csvs: &RetailTraitCsvs<'_>) -> Result<Self, TalentLayoutError> {
        let class_trees: HashSet<u32> = numbers(csvs.skill_line_x_trait_tree, ["TraitTreeID"])?
            .into_iter()
            .map(|[tree]| tree)
            .collect();
        let named = NamedNodes::read(
            &NodeCsvs {
                trait_node: csvs.trait_node,
                node_x_entry: csvs.node_x_entry,
                node_entry: csvs.node_entry,
                definition: csvs.definition,
                trait_edge: csvs.trait_edge,
                spell_name: csvs.spell_name,
                spell_misc: csvs.spell_misc,
                manifest: csvs.manifest,
            },
            |node| class_trees.contains(&node.tree),
        )?;
        let visibility = SpecVisibility::read(csvs)?;
        let hero_choice_rows = hero_choice_rows(csvs)?;

        let mut spec_trees: BTreeMap<u32, u32> = BTreeMap::new();
        for node in &named.nodes {
            for spec in visibility.named_specs(node.id) {
                if let Some(other) = spec_trees.insert(spec, node.tree)
                    && other != node.tree
                {
                    return Err(TalentLayoutError::SpecInSeveralTrees(spec));
                }
            }
        }

        let spec_classes: HashMap<u32, u32> = numbers(csvs.chr_specialization, ["ID", "ClassID"])?
            .into_iter()
            .map(|[spec, class]| (spec, class))
            .collect();
        let spec_names = non_empty_texts(csvs.chr_specialization, "ID", "Name_lang")?;
        let class_names = non_empty_texts(csvs.chr_classes, "ID", "Name_lang")?;
        let sub_tree_names = non_empty_texts(csvs.sub_tree, "ID", "Name_lang")?;

        let mut layouts = BTreeMap::new();
        for (spec, tree) in spec_trees {
            let unknown = || TalentLayoutError::UnknownSpec(spec);
            let class = *spec_classes.get(&spec).ok_or_else(unknown)?;
            let class_name = class_names.get(&class).ok_or_else(unknown)?;
            let spec_name = spec_names.get(&spec).ok_or_else(unknown)?;

            let mut hero_choices: Vec<HeroChoice> = hero_choice_rows
                .iter()
                .filter(|row| row.trait_tree == tree && visibility.visible(row.choice.node, spec))
                .map(|row| row.choice)
                .collect();
            hero_choices.sort_by_key(|choice| (choice.node, choice.entry));
            let offered: BTreeSet<u32> = hero_choices.iter().map(|choice| choice.tree).collect();
            let mut main = Vec::new();
            let mut hero: BTreeMap<u32, Vec<&TraitNode>> = BTreeMap::new();
            let visible = named
                .nodes
                .iter()
                .filter(|node| node.tree == tree && visibility.visible(node.id, spec));
            for node in visible {
                match node.sub_tree {
                    0 => main.push(node),
                    sub_tree if offered.contains(&sub_tree) => {
                        hero.entry(sub_tree).or_default().push(node);
                    }
                    _ => {}
                }
            }
            if let Some(&sub_tree) = offered.iter().find(|sub_tree| !hero.contains_key(sub_tree)) {
                return Err(TalentLayoutError::EmptyHeroTree { spec, sub_tree });
            }
            let class_area_end = class_area_end(tree, &main)?;
            let (class_nodes, spec_nodes): (Vec<&TraitNode>, Vec<&TraitNode>) =
                main.into_iter().partition(|node| node.x <= class_area_end);

            let trees = vec![
                named.tree(class, class_name, &class_nodes)?,
                named.tree(spec, spec_name, &spec_nodes)?,
            ];
            let hero = hero
                .into_iter()
                .map(|(sub_tree, nodes)| {
                    let name = sub_tree_names
                        .get(&sub_tree)
                        .ok_or(TalentLayoutError::UnnamedHeroTree(sub_tree))?;
                    named.tree(sub_tree, name, &nodes)
                })
                .collect::<Result<_, _>>()?;
            layouts.insert(
                spec,
                TalentLayout {
                    trees,
                    hero,
                    hero_choices,
                },
            );
        }
        Ok(Self { layouts })
    }

    /// Keyed by class ID: the class tree's three columns, each named by its classic tree.
    pub fn forever_from_csv(csvs: &TalentTreeCsvs<'_>) -> Result<Self, TalentLayoutError> {
        let trees = TalentTrees::from_csv(csvs)?;
        let named = NamedNodes::read(
            &NodeCsvs {
                trait_node: csvs.trait_node,
                node_x_entry: csvs.node_x_entry,
                node_entry: csvs.node_entry,
                definition: csvs.definition,
                trait_edge: csvs.trait_edge,
                spell_name: csvs.spell_name,
                spell_misc: csvs.spell_misc,
                manifest: csvs.manifest,
            },
            |node| trees.tree_of_node(node.id).is_some(),
        )?;

        let mut classes: BTreeMap<u32, BTreeMap<u32, (&TalentTree, Vec<&TraitNode>)>> =
            BTreeMap::new();
        for node in &named.nodes {
            if let Some(tree) = trees.tree_of_node(node.id) {
                classes
                    .entry(tree.class_id)
                    .or_default()
                    .entry(tree.id)
                    .or_insert_with(|| (tree, Vec::new()))
                    .1
                    .push(node);
            }
        }
        let mut layouts = BTreeMap::new();
        for (class, class_trees) in classes {
            let mut columns: Vec<(&TalentTree, Vec<&TraitNode>)> =
                class_trees.into_values().collect();
            columns.sort_by_key(|(_, nodes)| nodes.iter().map(|node| node.x).min());
            let trees = columns
                .iter()
                .map(|(tree, nodes)| named.tree(tree.id, &tree.name, nodes))
                .collect::<Result<_, _>>()?;
            layouts.insert(
                class,
                TalentLayout {
                    trees,
                    hero: Vec::new(),
                    hero_choices: Vec::new(),
                },
            );
        }
        Ok(Self { layouts })
    }

    pub fn get(&self, key: u32) -> Option<&TalentLayout> {
        self.layouts.get(&key)
    }

    pub fn len(&self) -> usize {
        self.layouts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layouts.is_empty()
    }

    /// The layouts for the web app by key; each entry's icon is a position in `iconNames`, or -1
    /// for none.
    pub fn to_json(&self) -> String {
        let mut icon_names = IconNames::default();
        let mut layouts = serde_json::Map::new();
        for (key, layout) in &self.layouts {
            let trees = trees_json(&layout.trees, &mut icon_names);
            let hero = trees_json(&layout.hero, &mut icon_names);
            let hero_choices: Vec<serde_json::Value> = layout
                .hero_choices
                .iter()
                .map(|choice| {
                    serde_json::json!({
                        "node": choice.node,
                        "entry": choice.entry,
                        "tree": choice.tree,
                    })
                })
                .collect();
            let layout =
                serde_json::json!({ "trees": trees, "hero": hero, "heroChoices": hero_choices });
            layouts.insert(key.to_string(), layout);
        }
        serde_json::json!({ "layouts": layouts, "iconNames": icon_names.into_names() }).to_string()
    }
}

fn trees_json<'a>(
    trees: &'a [LayoutTree],
    icon_names: &mut IconNames<'a>,
) -> Vec<serde_json::Value> {
    trees
        .iter()
        .map(|tree| tree_json(tree, icon_names))
        .collect()
}

fn tree_json<'a>(tree: &'a LayoutTree, icon_names: &mut IconNames<'a>) -> serde_json::Value {
    let nodes: Vec<serde_json::Value> = tree
        .nodes
        .iter()
        .map(|node| {
            let entries: Vec<serde_json::Value> = node
                .entries
                .iter()
                .map(|entry| {
                    let icon = entry
                        .icon
                        .as_deref()
                        .map_or(-1, |icon| icon_names.position(icon) as i64);
                    serde_json::json!({
                        "id": entry.id,
                        "name": entry.name,
                        "icon": icon,
                        "maxRank": entry.max_rank,
                    })
                })
                .collect();
            serde_json::json!({
                "id": node.id,
                "col": node.col,
                "row": node.row,
                "kind": node.kind.as_str(),
                "entries": entries,
            })
        })
        .collect();
    serde_json::json!({
        "id": tree.id,
        "name": tree.name,
        "nodes": nodes,
        "edges": tree.edges,
    })
}

impl NamedNodes {
    fn read(
        csvs: &NodeCsvs<'_>,
        wanted: impl Fn(&TraitNode) -> bool,
    ) -> Result<Self, TalentLayoutError> {
        let nodes: Vec<TraitNode> = signed(
            csvs.trait_node,
            [
                "ID",
                "TraitTreeID",
                "PosX",
                "PosY",
                "Type",
                "TraitSubTreeID",
            ],
        )?
        .into_iter()
        .filter_map(|[id, tree, x, y, kind, sub_tree]| {
            Some(TraitNode {
                id: u32::try_from(id).ok()?,
                tree: u32::try_from(tree).ok()?,
                x,
                y,
                kind,
                sub_tree: u32::try_from(sub_tree).ok()?,
            })
        })
        .filter(|node| wanted(node))
        .collect();
        let node_ids: HashSet<u32> = nodes.iter().map(|node| node.id).collect();

        let mut node_entries: Vec<[u32; 3]> = numbers(
            csvs.node_x_entry,
            ["TraitNodeID", "_Index", "TraitNodeEntryID"],
        )?;
        node_entries.retain(|[node, _, _]| node_ids.contains(node));
        node_entries.sort_unstable();
        let entry_rows: HashMap<u32, (u32, u32)> =
            numbers(csvs.node_entry, ["ID", "TraitDefinitionID", "MaxRanks"])?
                .into_iter()
                .map(|[entry, definition, max_rank]| (entry, (definition, max_rank)))
                .collect();
        let definitions: HashMap<u32, (u32, u32)> =
            numbers(csvs.definition, ["ID", "SpellID", "OverrideIcon"])?
                .into_iter()
                .map(|[definition, spell, icon]| (definition, (spell, icon)))
                .collect();
        let override_names = non_empty_texts(csvs.definition, "ID", "OverrideName_lang")?;
        let spell_names = non_empty_texts(csvs.spell_name, "ID", "Name_lang")?;
        let icon_files = read_icon_files(csvs.manifest)?;
        let spell_icons = SpellIconTable::from_spell_misc(csvs.spell_misc, &icon_files)?;

        let mut entries: HashMap<u32, Vec<LayoutEntry>> = HashMap::new();
        for [node, _, entry] in node_entries {
            let Some(&(definition, max_rank)) = entry_rows.get(&entry) else {
                continue;
            };
            let Some(&(spell, override_icon)) = definitions.get(&definition) else {
                continue;
            };
            let Some(name) = override_names
                .get(&definition)
                .or_else(|| spell_names.get(&spell))
            else {
                continue;
            };
            let icon = match override_icon {
                0 => spell_icons.icon(spell).map(str::to_string),
                file => Some(icon_or_file_id(&icon_files, file)),
            };
            entries.entry(node).or_default().push(LayoutEntry {
                id: entry,
                name: name.clone(),
                icon,
                max_rank,
            });
        }

        let nodes = nodes
            .into_iter()
            .filter(|node| entries.contains_key(&node.id))
            .collect();
        let mut edges = numbers(csvs.trait_edge, ["LeftTraitNodeID", "RightTraitNodeID"])?
            .into_iter()
            .map(|[from, to]| (from, to))
            .collect::<Vec<_>>();
        edges.sort_unstable();
        Ok(Self {
            nodes,
            entries,
            edges,
        })
    }

    fn tree(
        &self,
        id: u32,
        name: &str,
        nodes: &[&TraitNode],
    ) -> Result<LayoutTree, TalentLayoutError> {
        let min_x = nodes.iter().map(|node| node.x).min().unwrap_or(0);
        let min_y = nodes.iter().map(|node| node.y).min().unwrap_or(0);
        let mut layout_nodes = nodes
            .iter()
            .map(|node| {
                Ok(LayoutNode {
                    id: node.id,
                    col: (node.x - min_x) as f64 / GRID_STEP,
                    row: (node.y - min_y) as f64 / GRID_STEP,
                    kind: node_kind(node)?,
                    entries: self.entries.get(&node.id).cloned().unwrap_or_default(),
                })
            })
            .collect::<Result<Vec<_>, TalentLayoutError>>()?;
        layout_nodes.sort_by(|a, b| a.row.total_cmp(&b.row).then(a.col.total_cmp(&b.col)));
        let ids: HashSet<u32> = nodes.iter().map(|node| node.id).collect();
        let edges = self
            .edges
            .iter()
            .copied()
            .filter(|(from, to)| ids.contains(from) && ids.contains(to))
            .collect();
        Ok(LayoutTree {
            id,
            name: name.to_string(),
            nodes: layout_nodes,
            edges,
        })
    }
}

fn node_kind(node: &TraitNode) -> Result<NodeKind, TalentLayoutError> {
    match node.kind {
        0 => Ok(NodeKind::Single),
        1 => Ok(NodeKind::Tiered),
        2 => Ok(NodeKind::Choice),
        kind => Err(TalentLayoutError::UnknownNodeType {
            node: node.id,
            kind,
        }),
    }
}

fn class_area_end(tree: u32, nodes: &[&TraitNode]) -> Result<i64, TalentLayoutError> {
    let xs: Vec<i64> = nodes
        .iter()
        .map(|node| node.x)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    xs.windows(2)
        .map(|pair| (pair[1] - pair[0], pair[0]))
        .max()
        .filter(|&(gap, _)| gap >= MIN_CLASS_SPEC_GAP)
        .map(|(_, end)| end)
        .ok_or(TalentLayoutError::Unsplittable(tree))
}

impl SpecVisibility {
    fn read(csvs: &RetailTraitCsvs<'_>) -> Result<Self, TalentLayoutError> {
        let mut set_members: HashMap<u32, HashSet<u32>> = HashMap::new();
        for [spec, set] in numbers(csvs.spec_set_member, ["ChrSpecializationID", "SpecSet"])? {
            set_members.entry(set).or_default().insert(spec);
        }
        let conditions: HashMap<u32, (u32, u32)> =
            numbers(csvs.trait_cond, ["ID", "CondType", "SpecSetID", "Flags"])?
                .into_iter()
                .filter(|&[_, kind, _, _]| kind == VISIBLE_CONDITION)
                .map(|[cond, _, set, flags]| (cond, (set, flags)))
                .collect();
        let mut group_conds: HashMap<u32, Vec<u32>> = HashMap::new();
        for [group, cond] in numbers(csvs.group_x_cond, ["TraitNodeGroupID", "TraitCondID"])? {
            group_conds.entry(group).or_default().push(cond);
        }
        let node_conds = numbers(csvs.node_x_cond, ["TraitNodeID", "TraitCondID"])?
            .into_iter()
            .map(|[node, cond]| (node, cond));
        let group_node_conds = numbers(csvs.group_x_node, ["TraitNodeGroupID", "TraitNodeID"])?
            .into_iter()
            .flat_map(|[group, node]| {
                group_conds
                    .get(&group)
                    .into_iter()
                    .flatten()
                    .map(move |&cond| (node, cond))
            });

        let mut node_conditions: HashMap<u32, Vec<VisibleCondition>> = HashMap::new();
        for (node, cond) in node_conds.chain(group_node_conds) {
            if let Some(&(spec_set, flags)) = conditions.get(&cond) {
                node_conditions
                    .entry(node)
                    .or_default()
                    .push(VisibleCondition {
                        spec_set,
                        sufficient: flags & SUFFICIENT_FLAG != 0,
                    });
            }
        }
        Ok(Self {
            node_conditions,
            set_members,
        })
    }

    fn conditions(&self, node: u32) -> impl Iterator<Item = &VisibleCondition> {
        self.node_conditions.get(&node).into_iter().flatten()
    }

    fn named_specs(&self, node: u32) -> impl Iterator<Item = u32> + '_ {
        self.conditions(node)
            .filter_map(|condition| self.set_members.get(&condition.spec_set))
            .flatten()
            .copied()
    }

    // Conditions without a spec set (levels, quests, points spent) count as met: the layout shows
    // what a spec can reach.
    fn visible(&self, node: u32, spec: u32) -> bool {
        let mut failed = false;
        for condition in self.conditions(node) {
            let met = condition.spec_set == 0
                || self
                    .set_members
                    .get(&condition.spec_set)
                    .is_some_and(|specs| specs.contains(&spec));
            if met && condition.sufficient {
                return true;
            }
            failed |= !met;
        }
        !failed
    }
}

struct HeroChoiceRow {
    trait_tree: u32,
    choice: HeroChoice,
}

fn hero_choice_rows(csvs: &RetailTraitCsvs<'_>) -> Result<Vec<HeroChoiceRow>, TalentLayoutError> {
    let entry_sub_trees: HashMap<u32, u32> = numbers(csvs.node_entry, ["ID", "TraitSubTreeID"])?
        .into_iter()
        .filter(|&[_, sub_tree]| sub_tree != 0)
        .map(|[entry, sub_tree]| (entry, sub_tree))
        .collect();
    let node_trees: HashMap<u32, u32> = numbers(csvs.trait_node, ["ID", "TraitTreeID"])?
        .into_iter()
        .map(|[node, tree]| (node, tree))
        .collect();
    Ok(
        numbers(csvs.node_x_entry, ["TraitNodeID", "TraitNodeEntryID"])?
            .into_iter()
            .filter_map(|[node, entry]| {
                Some(HeroChoiceRow {
                    trait_tree: *node_trees.get(&node)?,
                    choice: HeroChoice {
                        node,
                        entry,
                        tree: *entry_sub_trees.get(&entry)?,
                    },
                })
            })
            .collect(),
    )
}
