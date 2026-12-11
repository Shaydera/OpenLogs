use thiserror::Error;

use crate::boss_portraits::{BossPortraitError, BossPortraitTable};
use crate::channel_spells::{ChannelSpellError, ChannelSpells};
use crate::dungeons::{DungeonTable, DungeonTableError};
use crate::enchants::{EnchantTable, EnchantTableError};
use crate::fetch::{Fetch, FetchError};
use crate::hotfixes::{HotfixPage, HotfixPageError, HotfixRow, read_hotfix_page};
use crate::items::{ItemCsvs, ItemTable, ItemTableError};
use crate::map_art::{MapArtError, MapArtTable};
use crate::spell_classes::{SpellClasses, SpellClassesError};
use crate::spell_icons::{SpellIconError, SpellIconTable};
use crate::talent_trees::{TalentTreeCsvs, TalentTrees, TalentTreesError};

pub const WAGO_SPELL_MISC_URL: &str = "https://wago.tools/db2/SpellMisc/csv";
pub const WAGO_SPELL_CLASS_OPTIONS_URL: &str = "https://wago.tools/db2/SpellClassOptions/csv";
pub const WAGO_SPELL_EFFECT_URL: &str = "https://wago.tools/db2/SpellEffect/csv";
pub const WAGO_MANIFEST_URL: &str = "https://wago.tools/db2/ManifestInterfaceData/csv";
pub const WAGO_MAP_CHALLENGE_MODE_URL: &str = "https://wago.tools/db2/MapChallengeMode/csv";
pub const WAGO_DUNGEON_ENCOUNTER_URL: &str = "https://wago.tools/db2/DungeonEncounter/csv";
pub const WAGO_JOURNAL_ENCOUNTER_URL: &str = "https://wago.tools/db2/JournalEncounter/csv";
pub const WAGO_JOURNAL_ENCOUNTER_CREATURE_URL: &str =
    "https://wago.tools/db2/JournalEncounterCreature/csv";
pub const WAGO_UI_MAP_ASSIGNMENT_URL: &str = "https://wago.tools/db2/UiMapAssignment/csv";
pub const WAGO_UI_MAP_GROUP_MEMBER_URL: &str = "https://wago.tools/db2/UiMapGroupMember/csv";
pub const WAGO_AREA_TABLE_URL: &str = "https://wago.tools/db2/AreaTable/csv";
pub const WAGO_MAP_URL: &str = "https://wago.tools/db2/Map/csv";
/// The newest build of each product, as `{ "<product>": { "version": "…" }, … }`.
pub const WAGO_LATEST_BUILDS_URL: &str = "https://wago.tools/api/builds/latest";
pub const FOREVER_PRODUCT: &str = "wowf";
pub const WAGO_HOTFIXES_URL: &str = "https://wago.tools/hotfixes";
// A search the site stopped filtering would list every hotfix (about 300k pages) and outlast the
// release job; today's item search lists about 730.
const MAX_HOTFIX_PAGES: u32 = 1500;
const HOTFIX_PAGE_ATTEMPTS: u32 = 3;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("download failed: {0}")]
    Fetch(#[from] FetchError),
    #[error("downloaded spell icon data is invalid: {0}")]
    SpellIcons(#[from] SpellIconError),
    #[error("downloaded channel spell data is invalid: {0}")]
    ChannelSpells(#[from] ChannelSpellError),
    #[error("downloaded spell class data is invalid: {0}")]
    SpellClasses(#[from] SpellClassesError),
    #[error("downloaded dungeon data is invalid: {0}")]
    Dungeons(#[from] DungeonTableError),
    #[error("downloaded boss portrait data is invalid: {0}")]
    BossPortraits(#[from] BossPortraitError),
    #[error("downloaded map art data is invalid: {0}")]
    MapArt(#[from] MapArtError),
    #[error("downloaded talent tree data is invalid: {0}")]
    TalentTrees(#[from] TalentTreesError),
    #[error("downloaded item data is invalid: {0}")]
    Items(#[from] ItemTableError),
    #[error("downloaded enchant data is invalid: {0}")]
    Enchants(#[from] EnchantTableError),
    #[error("downloaded build list is invalid: {0}")]
    Builds(#[from] serde_json::Error),
    #[error("wago.tools lists no build of {0}")]
    NoBuild(&'static str),
}

/// Why no item hotfix was merged; the item names then come from the `ItemSparse` export only.
#[derive(Debug, Error)]
pub enum HotfixError {
    #[error("build {0} has no build number")]
    Build(String),
    #[error("hotfix page {page} could not be read: {error}")]
    Page { page: u32, error: HotfixPageError },
    #[error("the hotfix search lists {0} pages, more than {MAX_HOTFIX_PAGES}")]
    TooManyPages(u32),
    #[error("the hotfix search named no weapon, armour or gem")]
    NoItems,
}

/// The tables read from the spells' `SpellMisc` rows.
pub struct SpellTables {
    pub icons: SpellIconTable,
    pub channels: ChannelSpells,
}

/// Item and enchant names for the gear players log.
pub struct GearTables {
    pub items: ItemTable,
    pub enchants: EnchantTable,
}

/// The spell tables of the Forever build they were exported from.
pub struct ForeverTables {
    pub build: String,
    pub spells: SpellTables,
    pub classes: SpellClasses,
    pub talent_trees: TalentTrees,
    pub gear: GearTables,
}

/// Builds the spell icon and channel tables from the wago.tools exports.
pub fn download_spell_tables<F: Fetch>(fetch: &F) -> Result<SpellTables, DownloadError> {
    let manifest = fetch.get(WAGO_MANIFEST_URL)?;
    spell_tables(fetch, None, &manifest)
}

/// Builds the class and crowd-control spell table from the wago.tools exports.
pub fn download_spell_classes<F: Fetch>(fetch: &F) -> Result<SpellClasses, DownloadError> {
    spell_classes(fetch, None)
}

/// Builds the item and enchant tables from the wago.tools exports.
pub fn download_gear_tables<F: Fetch>(fetch: &F) -> Result<GearTables, DownloadError> {
    let manifest = fetch.get(WAGO_MANIFEST_URL)?;
    gear_tables(fetch, None, &manifest)
}

/// Builds the spell tables of the newest Forever build.
pub fn download_forever_tables<F: Fetch>(fetch: &F) -> Result<ForeverTables, DownloadError> {
    let build = latest_build(fetch, FOREVER_PRODUCT)?;
    let manifest = fetch.get(&table_url(WAGO_MANIFEST_URL, Some(&build)))?;
    Ok(ForeverTables {
        spells: spell_tables(fetch, Some(&build), &manifest)?,
        classes: spell_classes(fetch, Some(&build))?,
        talent_trees: talent_trees(fetch, &build, &manifest)?,
        gear: gear_tables(fetch, Some(&build), &manifest)?,
        build,
    })
}

/// Names Forever items from the build's item hotfixes, which name many items its `ItemSparse`
/// export lacks. Returns the items merged; on an error the tables keep the export's names.
pub fn merge_forever_item_hotfixes<F: Fetch>(
    fetch: &F,
    forever: &mut ForeverTables,
) -> Result<usize, HotfixError> {
    let rows = crawl_item_hotfixes(fetch, &forever.build)?;
    let items = forever.gear.items.hotfix_items(rows);
    match forever.gear.items.merge_hotfixes(items) {
        0 => Err(HotfixError::NoItems),
        merged => Ok(merged),
    }
}

fn crawl_item_hotfixes<F: Fetch>(fetch: &F, build: &str) -> Result<Vec<HotfixRow>, HotfixError> {
    let build_number = build
        .rsplit('.')
        .next()
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| HotfixError::Build(build.to_string()))?;
    let mut rows = Vec::new();
    let mut page = 1;
    loop {
        // `%` is a wildcard in the site's search and `[` matches only rows that still carry data:
        // "enus% <build> itemsparse [" lists the build's enUS ItemSparse hotfixes.
        let url = format!(
            "{WAGO_HOTFIXES_URL}?search=enus%25%20{build_number}%20itemsparse%20%5B&page={page}"
        );
        let read = hotfix_page(fetch, &url).map_err(|error| HotfixError::Page { page, error })?;
        if read.last_page > MAX_HOTFIX_PAGES {
            return Err(HotfixError::TooManyPages(read.last_page));
        }
        rows.extend(read.rows);
        if page >= read.last_page {
            return Ok(rows);
        }
        page += 1;
    }
}

fn hotfix_page<F: Fetch>(fetch: &F, url: &str) -> Result<HotfixPage, HotfixPageError> {
    let mut attempt = 1;
    loop {
        let read = fetch
            .get(url)
            .map_err(HotfixPageError::Fetch)
            .and_then(|html| read_hotfix_page(&html));
        match read {
            Err(_) if attempt < HOTFIX_PAGE_ATTEMPTS => attempt += 1,
            read => return read,
        }
    }
}

fn gear_tables<F: Fetch>(
    fetch: &F,
    build: Option<&str>,
    manifest: &[u8],
) -> Result<GearTables, DownloadError> {
    let table = |name: &str| db2_table(fetch, name, build);
    Ok(GearTables {
        items: ItemTable::from_csv(&ItemCsvs {
            item_sparse: &table("ItemSparse")?,
            item: &table("Item")?,
            modified_appearance: &table("ItemModifiedAppearance")?,
            appearance: &table("ItemAppearance")?,
            manifest,
        })?,
        enchants: EnchantTable::from_csv(&table("SpellItemEnchantment")?)?,
    })
}

fn talent_trees<F: Fetch>(
    fetch: &F,
    build: &str,
    manifest: &[u8],
) -> Result<TalentTrees, DownloadError> {
    let table = |name: &str| db2_table(fetch, name, Some(build));
    Ok(TalentTrees::from_csv(&TalentTreeCsvs {
        trait_node: &table("TraitNode")?,
        node_x_entry: &table("TraitNodeXTraitNodeEntry")?,
        node_entry: &table("TraitNodeEntry")?,
        definition: &table("TraitDefinition")?,
        talent: &table("Talent")?,
        talent_tab: &table("TalentTab")?,
        skill_line_x_trait_tree: &table("SkillLineXTraitTree")?,
        chr_specialization: &table("ChrSpecialization")?,
        manifest,
    })?)
}

fn latest_build<F: Fetch>(fetch: &F, product: &'static str) -> Result<String, DownloadError> {
    let builds: serde_json::Value = serde_json::from_slice(&fetch.get(WAGO_LATEST_BUILDS_URL)?)?;
    builds[product]["version"]
        .as_str()
        .map(str::to_string)
        .ok_or(DownloadError::NoBuild(product))
}

fn db2_table<F: Fetch>(fetch: &F, name: &str, build: Option<&str>) -> Result<Vec<u8>, FetchError> {
    fetch.get(&table_url(
        &format!("https://wago.tools/db2/{name}/csv"),
        build,
    ))
}

/// A table of `build`, or of the newest retail build without one.
fn table_url(base: &str, build: Option<&str>) -> String {
    match build {
        Some(build) => format!("{base}?build={build}"),
        None => base.to_string(),
    }
}

fn spell_tables<F: Fetch>(
    fetch: &F,
    build: Option<&str>,
    manifest: &[u8],
) -> Result<SpellTables, DownloadError> {
    let spell_misc = fetch.get(&table_url(WAGO_SPELL_MISC_URL, build))?;
    Ok(SpellTables {
        icons: SpellIconTable::from_csv(&spell_misc, manifest)?,
        channels: ChannelSpells::from_csv(&spell_misc)?,
    })
}

fn spell_classes<F: Fetch>(fetch: &F, build: Option<&str>) -> Result<SpellClasses, DownloadError> {
    let spell_class_options = fetch.get(&table_url(WAGO_SPELL_CLASS_OPTIONS_URL, build))?;
    let spell_effect = fetch.get(&table_url(WAGO_SPELL_EFFECT_URL, build))?;
    Ok(SpellClasses::from_csv(&spell_class_options, &spell_effect)?)
}

/// Builds the Mythic+ dungeon table from the wago.tools exports.
pub fn download_dungeons<F: Fetch>(fetch: &F) -> Result<DungeonTable, DownloadError> {
    let keys = fetch.get(WAGO_MAP_CHALLENGE_MODE_URL)?;
    let encounters = fetch.get(WAGO_DUNGEON_ENCOUNTER_URL)?;
    Ok(DungeonTable::from_csv(&keys, &encounters)?)
}

/// Builds the boss portrait table from the wago.tools exports.
pub fn download_boss_portraits<F: Fetch>(fetch: &F) -> Result<BossPortraitTable, DownloadError> {
    let encounters = fetch.get(WAGO_JOURNAL_ENCOUNTER_URL)?;
    let creatures = fetch.get(WAGO_JOURNAL_ENCOUNTER_CREATURE_URL)?;
    let manifest = fetch.get(WAGO_MANIFEST_URL)?;
    Ok(BossPortraitTable::from_csv(
        &encounters,
        &creatures,
        &manifest,
    )?)
}

/// Builds the replay's map art index from the wago.tools exports.
pub fn download_map_art<F: Fetch>(fetch: &F) -> Result<MapArtTable, DownloadError> {
    let assignments = fetch.get(WAGO_UI_MAP_ASSIGNMENT_URL)?;
    let group_members = fetch.get(WAGO_UI_MAP_GROUP_MEMBER_URL)?;
    let areas = fetch.get(WAGO_AREA_TABLE_URL)?;
    let maps = fetch.get(WAGO_MAP_URL)?;
    let encounters = fetch.get(WAGO_JOURNAL_ENCOUNTER_URL)?;
    Ok(MapArtTable::from_csv(
        &assignments,
        &group_members,
        &areas,
        &maps,
        &encounters,
    )?)
}
