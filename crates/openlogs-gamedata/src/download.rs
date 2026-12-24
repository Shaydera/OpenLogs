use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::boss_portraits::{BossPortraitError, BossPortraitTable};
use crate::channel_spells::{ChannelSpellError, ChannelSpells};
use crate::dungeons::{DungeonTable, DungeonTableError};
use crate::enchants::{EnchantTable, EnchantTableError};
use crate::fetch::{Fetch, FetchError, Retry};
use crate::hotfixes::{HotfixPage, HotfixPageError, HotfixRow, read_hotfix_page};
use crate::items::{ItemCsvs, ItemTable, ItemTableError};
use crate::map_art::{MapArtError, MapArtTable};
use crate::specs::specs;
use crate::spell_classes::{SpellClasses, SpellClassesError};
use crate::spell_icons::{SpellIconError, SpellIconTable};
use crate::talent_layouts::{RetailTraitCsvs, TalentLayoutError, TalentLayouts};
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
pub const RETAIL_PRODUCT: &str = "wow";
pub const FOREVER_PRODUCT: &str = "wowf";
pub const WAGO_HOTFIXES_URL: &str = "https://wago.tools/hotfixes";
// A search the site stopped filtering would list every hotfix (about 300k pages), which fails at
// once instead of crawling until the deadline; today's item search lists about 730.
const MAX_HOTFIX_PAGES: u32 = 1500;
// The site runs a search for each page (2–8 s); more parallel searches risk being turned away.
const HOTFIX_CRAWLERS: usize = 4;
// Leaves the rest of the release's 90-minute game-data job time to finish.
const HOTFIX_CRAWL_TIME: Duration = Duration::from_secs(45 * 60);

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
    #[error("downloaded talent layout data is invalid: {0}")]
    TalentLayouts(#[from] TalentLayoutError),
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
    #[error("the hotfix crawl ran out of time before page {0}")]
    OutOfTime(u32),
    #[error("the hotfix search named no weapon, armour or gem")]
    NoItems,
}

/// When the item hotfix crawl gives up, and how it asks a failed page again.
pub struct HotfixCrawl {
    pub deadline: Instant,
    pub retry: Retry,
}

impl HotfixCrawl {
    /// The bounds of an export: 45 minutes from now, each page tried like any download.
    pub fn from_now() -> Self {
        Self {
            deadline: Instant::now() + HOTFIX_CRAWL_TIME,
            retry: Retry::DOWNLOADS,
        }
    }
}

/// The tables read from the spells' `SpellMisc` rows.
pub struct SpellTables {
    pub icons: SpellIconTable,
    pub channels: ChannelSpells,
}

/// The retail tables read from the `SpellMisc` and `ManifestInterfaceData` exports.
pub struct RetailTables {
    pub spells: SpellTables,
    pub gear: GearTables,
    pub talent_layouts: TalentLayouts,
    pub boss_portraits: BossPortraitTable,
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
    pub talent_layouts: TalentLayouts,
    pub gear: GearTables,
}

/// Builds the class and crowd-control spell table of `build` from the wago.tools exports.
pub fn download_spell_classes<F: Fetch>(
    fetch: &F,
    build: &str,
) -> Result<SpellClasses, DownloadError> {
    spell_classes(fetch, build)
}

/// Builds the retail tables of `build` that read the `SpellMisc` and `ManifestInterfaceData`
/// exports, downloading each of the two once.
pub fn download_retail_tables<F: Fetch>(
    fetch: &F,
    build: &str,
) -> Result<RetailTables, DownloadError> {
    let manifest = fetch.get(&table_url(WAGO_MANIFEST_URL, build))?;
    let spell_misc = fetch.get(&table_url(WAGO_SPELL_MISC_URL, build))?;
    Ok(RetailTables {
        spells: spell_tables(&spell_misc, &manifest)?,
        gear: gear_tables(fetch, build, &manifest)?,
        talent_layouts: retail_talent_layouts(fetch, build, &spell_misc, &manifest)?,
        boss_portraits: boss_portraits(fetch, build, &manifest)?,
    })
}

fn retail_talent_layouts<F: Fetch>(
    fetch: &F,
    build: &str,
    spell_misc: &[u8],
    manifest: &[u8],
) -> Result<TalentLayouts, DownloadError> {
    let table = |name: &str| download_table(fetch, name, build);
    let layouts = TalentLayouts::retail_from_csv(&RetailTraitCsvs {
        trait_node: &table("TraitNode")?,
        node_x_entry: &table("TraitNodeXTraitNodeEntry")?,
        node_entry: &table("TraitNodeEntry")?,
        definition: &table("TraitDefinition")?,
        trait_edge: &table("TraitEdge")?,
        trait_cond: &table("TraitCond")?,
        node_x_cond: &table("TraitNodeXTraitCond")?,
        group_x_node: &table("TraitNodeGroupXTraitNode")?,
        group_x_cond: &table("TraitNodeGroupXTraitCond")?,
        spec_set_member: &table("SpecSetMember")?,
        sub_tree: &table("TraitSubTree")?,
        skill_line_x_trait_tree: &table("SkillLineXTraitTree")?,
        chr_specialization: &table("ChrSpecialization")?,
        chr_classes: &table("ChrClasses")?,
        spell_name: &table("SpellName")?,
        spell_misc,
        manifest,
    })?;
    if let Some(spec) = specs().iter().find(|spec| layouts.get(spec.id).is_none()) {
        return Err(TalentLayoutError::NoTree(spec.id).into());
    }
    Ok(layouts)
}

/// Builds the spell tables of the Forever `build`.
pub fn download_forever_tables<F: Fetch>(
    fetch: &F,
    build: &str,
) -> Result<ForeverTables, DownloadError> {
    let manifest = fetch.get(&table_url(WAGO_MANIFEST_URL, build))?;
    let spell_misc = fetch.get(&table_url(WAGO_SPELL_MISC_URL, build))?;
    let (talent_trees, talent_layouts) = talent_tables(fetch, build, &spell_misc, &manifest)?;
    Ok(ForeverTables {
        spells: spell_tables(&spell_misc, &manifest)?,
        classes: spell_classes(fetch, build)?,
        talent_trees,
        talent_layouts,
        gear: gear_tables(fetch, build, &manifest)?,
        build: build.to_string(),
    })
}

/// Names Forever items from the build's item hotfixes, which name many items its `ItemSparse`
/// export lacks. Returns the items merged; on an error the tables keep the export's names.
pub fn merge_forever_item_hotfixes<F: Fetch>(
    fetch: &F,
    forever: &mut ForeverTables,
    crawl: &HotfixCrawl,
) -> Result<usize, HotfixError> {
    let rows = crawl_item_hotfixes(fetch, &forever.build, crawl)?;
    let items = forever.gear.items.hotfix_items(rows);
    match forever.gear.items.merge_hotfixes(items) {
        0 => Err(HotfixError::NoItems),
        merged => Ok(merged),
    }
}

fn crawl_item_hotfixes<F: Fetch>(
    fetch: &F,
    build: &str,
    crawl: &HotfixCrawl,
) -> Result<Vec<HotfixRow>, HotfixError> {
    let build_number = build
        .rsplit('.')
        .next()
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| HotfixError::Build(build.to_string()))?;
    // `%` is a wildcard in the site's search and `[` matches only rows that still carry data:
    // "enus% <build> itemsparse [" lists the build's enUS ItemSparse hotfixes.
    let read_page = |page| {
        let url = format!(
            "{WAGO_HOTFIXES_URL}?search=enus%25%20{build_number}%20itemsparse%20%5B&page={page}"
        );
        hotfix_page(fetch, &url, page, crawl)
    };
    let first = read_page(1)?;
    if first.last_page > MAX_HOTFIX_PAGES {
        return Err(HotfixError::TooManyPages(first.last_page));
    }
    let next_page = AtomicU32::new(2);
    let failed = AtomicBool::new(false);
    let crawler = || -> Result<Vec<(u32, Vec<HotfixRow>)>, HotfixError> {
        let mut pages = Vec::new();
        loop {
            let page = next_page.fetch_add(1, Ordering::Relaxed);
            if page > first.last_page || failed.load(Ordering::Relaxed) {
                return Ok(pages);
            }
            match read_page(page) {
                Ok(read) => pages.push((page, read.rows)),
                Err(error) => {
                    failed.store(true, Ordering::Relaxed);
                    return Err(error);
                }
            }
        }
    };
    let crawled = thread::scope(|scope| {
        let crawlers: Vec<_> = (0..HOTFIX_CRAWLERS).map(|_| scope.spawn(crawler)).collect();
        crawlers
            .into_iter()
            .map(|crawler| crawler.join().expect("a hotfix crawler panicked"))
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut pages: Vec<(u32, Vec<HotfixRow>)> = crawled.into_iter().flatten().collect();
    pages.sort_unstable_by_key(|&(page, _)| page);
    let mut rows = first.rows;
    rows.extend(pages.into_iter().flat_map(|(_, rows)| rows));
    Ok(rows)
}

fn hotfix_page<F: Fetch>(
    fetch: &F,
    url: &str,
    page: u32,
    crawl: &HotfixCrawl,
) -> Result<HotfixPage, HotfixError> {
    crawl.retry.run(
        || (Instant::now() >= crawl.deadline).then_some(HotfixError::OutOfTime(page)),
        || {
            fetch
                .get(url)
                .map_err(HotfixPageError::Fetch)
                .and_then(|html| read_hotfix_page(&html))
                .map_err(|error| HotfixError::Page { page, error })
        },
    )
}

fn gear_tables<F: Fetch>(
    fetch: &F,
    build: &str,
    manifest: &[u8],
) -> Result<GearTables, DownloadError> {
    let table = |name: &str| download_table(fetch, name, build);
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

fn talent_tables<F: Fetch>(
    fetch: &F,
    build: &str,
    spell_misc: &[u8],
    manifest: &[u8],
) -> Result<(TalentTrees, TalentLayouts), DownloadError> {
    let table = |name: &str| download_table(fetch, name, build);
    let csvs = TalentTreeCsvs {
        trait_node: &table("TraitNode")?,
        node_x_entry: &table("TraitNodeXTraitNodeEntry")?,
        node_entry: &table("TraitNodeEntry")?,
        definition: &table("TraitDefinition")?,
        trait_edge: &table("TraitEdge")?,
        talent: &table("Talent")?,
        talent_tab: &table("TalentTab")?,
        skill_line_x_trait_tree: &table("SkillLineXTraitTree")?,
        chr_specialization: &table("ChrSpecialization")?,
        spell_name: &table("SpellName")?,
        spell_misc,
        manifest,
    };
    Ok((
        TalentTrees::from_csv(&csvs)?,
        TalentLayouts::forever_from_csv(&csvs)?,
    ))
}

/// The newest build of `product` that wago.tools lists: [`RETAIL_PRODUCT`] or
/// [`FOREVER_PRODUCT`].
pub fn latest_build<F: Fetch>(fetch: &F, product: &'static str) -> Result<String, DownloadError> {
    let builds: serde_json::Value = serde_json::from_slice(&fetch.get(WAGO_LATEST_BUILDS_URL)?)?;
    builds[product]["version"]
        .as_str()
        .map(str::to_string)
        .ok_or(DownloadError::NoBuild(product))
}

/// The export of the game table `name`.
pub fn download_table<F: Fetch>(fetch: &F, name: &str, build: &str) -> Result<Vec<u8>, FetchError> {
    fetch.get(&table_url(
        &format!("https://wago.tools/db2/{name}/csv"),
        build,
    ))
}

// Always with a build: without one wago.tools serves its newest build of any product, often a
// PTR that lacks tables the live game has.
fn table_url(base: &str, build: &str) -> String {
    format!("{base}?build={build}")
}

fn spell_tables(spell_misc: &[u8], manifest: &[u8]) -> Result<SpellTables, DownloadError> {
    Ok(SpellTables {
        icons: SpellIconTable::from_csv(spell_misc, manifest)?,
        channels: ChannelSpells::from_csv(spell_misc)?,
    })
}

fn spell_classes<F: Fetch>(fetch: &F, build: &str) -> Result<SpellClasses, DownloadError> {
    let spell_class_options = fetch.get(&table_url(WAGO_SPELL_CLASS_OPTIONS_URL, build))?;
    let spell_effect = fetch.get(&table_url(WAGO_SPELL_EFFECT_URL, build))?;
    Ok(SpellClasses::from_csv(&spell_class_options, &spell_effect)?)
}

/// Builds the Mythic+ dungeon table of `build` from the wago.tools exports.
pub fn download_dungeons<F: Fetch>(fetch: &F, build: &str) -> Result<DungeonTable, DownloadError> {
    let keys = fetch.get(&table_url(WAGO_MAP_CHALLENGE_MODE_URL, build))?;
    let encounters = fetch.get(&table_url(WAGO_DUNGEON_ENCOUNTER_URL, build))?;
    Ok(DungeonTable::from_csv(&keys, &encounters)?)
}

fn boss_portraits<F: Fetch>(
    fetch: &F,
    build: &str,
    manifest: &[u8],
) -> Result<BossPortraitTable, DownloadError> {
    let encounters = fetch.get(&table_url(WAGO_JOURNAL_ENCOUNTER_URL, build))?;
    let creatures = fetch.get(&table_url(WAGO_JOURNAL_ENCOUNTER_CREATURE_URL, build))?;
    Ok(BossPortraitTable::from_csv(
        &encounters,
        &creatures,
        manifest,
    )?)
}

/// The `Map` export of `build`.
pub fn download_map_table<F: Fetch>(fetch: &F, build: &str) -> Result<Vec<u8>, FetchError> {
    fetch.get(&table_url(WAGO_MAP_URL, build))
}

/// A file of the game's `build` by its FileDataID.
pub fn download_file<F: Fetch>(fetch: &F, file: u32, build: &str) -> Result<Vec<u8>, FetchError> {
    fetch.get(&format!(
        "https://wago.tools/api/casc/{file}?version={build}"
    ))
}

/// Builds the replay's map art index of `build` from the wago.tools exports.
pub fn download_map_art<F: Fetch>(fetch: &F, build: &str) -> Result<MapArtTable, DownloadError> {
    let assignments = fetch.get(&table_url(WAGO_UI_MAP_ASSIGNMENT_URL, build))?;
    let group_members = fetch.get(&table_url(WAGO_UI_MAP_GROUP_MEMBER_URL, build))?;
    let areas = fetch.get(&table_url(WAGO_AREA_TABLE_URL, build))?;
    let maps = download_map_table(fetch, build)?;
    let encounters = fetch.get(&table_url(WAGO_JOURNAL_ENCOUNTER_URL, build))?;
    Ok(MapArtTable::from_csv(
        &assignments,
        &group_members,
        &areas,
        &maps,
        &encounters,
    )?)
}
