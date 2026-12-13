use std::sync::Mutex;
use std::time::{Duration, Instant};

use openlogs_gamedata::{
    DownloadError, FOREVER_PRODUCT, Fetch, FetchError, ForeverTables, HotfixCrawl, HotfixError,
    HotfixPageError, RETAIL_PRODUCT, Retry, WAGO_HOTFIXES_URL, WAGO_LATEST_BUILDS_URL,
    download_dungeons, download_forever_tables, download_map_art, download_spell_classes,
    latest_build, merge_forever_item_hotfixes,
};

const SPELL_MISC: &str =
    "ID,Attributes_1,DifficultyID,SpellIconFileDataID,SpellID\n1,0,0,132276,5487\n";
const MANIFEST: &str =
    "ID,FilePath,FileName\n132276,Interface\\ICONS\\,Ability_Racial_BearForm.blp\n";
const SPELL_CLASS_OPTIONS: &str = "ID,SpellID,SpellClassSet\n1,5487,7\n";
const SPELL_EFFECT: &str = "ID,EffectAura,SpellID\n1,0,5487\n";
/// The druid tree with one talent in each column: Balance, Feral Combat, Restoration.
const TRAIT_NODE: &str = "ID,TraitTreeID,PosX,PosY,Type,TraitSubTreeID\n0,1089,1000,600,0,0\n1,1089,5000,600,0,0\n2,1089,9000,600,0,0\n";
const NODE_X_ENTRY: &str = "TraitNodeID,TraitNodeEntryID,_Index\n0,10,0\n1,11,0\n2,12,0\n";
const NODE_ENTRY: &str = "ID,TraitDefinitionID,MaxRanks\n10,20,5\n11,21,5\n12,22,5\n";
const DEFINITION: &str =
    "ID,SpellID,OverrideName_lang,OverrideIcon\n20,16814,,0\n21,16934,,0\n22,17050,,0\n";
const TRAIT_EDGE: &str = "LeftTraitNodeID,RightTraitNodeID\n";
const SPELL_NAME: &str =
    "ID,Name_lang\n16814,Starlight Wrath\n16934,Ferocity\n17050,Improved Rejuvenation\n";
const TALENT: &str = "TabID,SpellRank_0\n283,16814\n281,16934\n282,17050\n";
const TALENT_TAB: &str = "ID,Name_lang,ClassMask,SpellIconID\n283,Balance,1024,132276\n281,Feral Combat,1024,132276\n282,Restoration,1024,132276\n";
const SKILL_LINE_X_TRAIT_TREE: &str = "SkillLineID,TraitTreeID\n574,1089\n";
const CHR_SPECIALIZATION: &str = "ID,ClassID\n1484,11\n";
const ITEM: &str = "ID,ClassID,IconFileDataID\n1001,4,132276\n1002,4,132276\n";
const ITEM_SPARSE: &str = "ID,Display_lang,OverallQualityID\n1001,Bark Helm,2\n";
const ITEM_MODIFIED_APPEARANCE: &str = "ID,ItemID,ItemAppearanceID,OrderIndex\n";
const ITEM_APPEARANCE: &str = "ID,DefaultIconFileDataID\n";
const SPELL_ITEM_ENCHANTMENT: &str = "ID,Name_lang\n1,Bark Polish\n";
const HOTFIX_SEARCH: &str = "?search=enus%25%2070959%20itemsparse%20%5B&page=";

/// Answers wago.tools requests from fixed tables and records every URL asked for.
struct FakeWago {
    latest_builds: &'static str,
    hotfix_pages: Vec<String>,
    failing_hotfix_requests: Mutex<usize>,
    unanswered_hotfix_page: Option<usize>,
    asked: Mutex<Vec<String>>,
}

impl FakeWago {
    fn new(latest_builds: &'static str) -> Self {
        Self {
            latest_builds,
            hotfix_pages: Vec::new(),
            failing_hotfix_requests: Mutex::new(0),
            unanswered_hotfix_page: None,
            asked: Mutex::new(Vec::new()),
        }
    }

    fn forever() -> Self {
        Self::new(
            r#"{"wow":{"version":"12.1.5.70961"},"wowxptr":{"version":"12.2.0.70990"},"wowf":{"version":"1.60.1.70959"}}"#,
        )
    }

    fn hotfix_page(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let mut failing = self.failing_hotfix_requests.lock().unwrap();
        let page = url
            .strip_prefix(&format!("{WAGO_HOTFIXES_URL}{HOTFIX_SEARCH}"))
            .and_then(|page| page.parse::<usize>().ok());
        if page.is_some() && page == self.unanswered_hotfix_page {
            return Err(connection_reset(url));
        }
        if *failing > 0 {
            *failing -= 1;
            return Err(connection_reset(url));
        }
        let page = page
            .and_then(|page| self.hotfix_pages.get(page - 1))
            .ok_or_else(|| not_found(url))?;
        Ok(page.as_bytes().to_vec())
    }
}

fn connection_reset(url: &str) -> FetchError {
    FetchError::Transport {
        url: url.to_string(),
        message: "connection reset".to_string(),
    }
}

fn not_found(url: &str) -> FetchError {
    FetchError::Status {
        url: url.to_string(),
        code: 404,
    }
}

fn hotfix_page(last_page: u32, rows: &[(u32, u32, &str)]) -> String {
    let data: Vec<serde_json::Value> = rows
        .iter()
        .map(|&(item, push, name)| {
            serde_json::json!({
                "push_id": push, "record_id": item, "status": 1, "table_name": "ItemSparse",
                "locale": "enUS", "data": [item, name, 3],
            })
        })
        .collect();
    let page =
        serde_json::json!({ "props": { "hotfixes": { "data": data, "last_page": last_page } } });
    // The site escapes its `data-page` attribute this way.
    let escaped = page
        .to_string()
        .replace('&', "&amp;")
        .replace('"', "&quot;");
    format!("<div id=\"app\" data-page=\"{escaped}\"></div>")
}

fn crawl_until(deadline: Instant) -> HotfixCrawl {
    HotfixCrawl {
        deadline,
        retry: Retry {
            attempts: 3,
            first_wait: Duration::ZERO,
        },
    }
}

fn forever_tables(wago: &FakeWago) -> Result<ForeverTables, DownloadError> {
    download_forever_tables(wago, &latest_build(wago, FOREVER_PRODUCT)?)
}

fn unhurried_crawl() -> HotfixCrawl {
    crawl_until(Instant::now() + Duration::from_secs(600))
}

impl Fetch for FakeWago {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.asked.lock().unwrap().push(url.to_string());
        if url.starts_with(WAGO_HOTFIXES_URL) {
            return self.hotfix_page(url);
        }
        let table = url
            .strip_prefix("https://wago.tools/db2/")
            .and_then(|rest| rest.split('/').next());
        // The site answers an unbuilt request from its newest build of any product, a PTR without
        // some tables, with HTTP 400.
        if table.is_some() && !url.contains("?build=") {
            return Err(FetchError::Status {
                url: url.to_string(),
                code: 400,
            });
        }
        let fixture: Option<&[u8]> = match table {
            Some("MapChallengeMode") => Some(include_bytes!("fixtures/MapChallengeMode.csv")),
            Some("DungeonEncounter") => Some(include_bytes!("fixtures/DungeonEncounter.csv")),
            Some("UiMapAssignment") => Some(include_bytes!("fixtures/UiMapAssignment.csv")),
            Some("UiMapGroupMember") => Some(include_bytes!("fixtures/UiMapGroupMember.csv")),
            Some("AreaTable") => Some(include_bytes!("fixtures/AreaTable.csv")),
            Some("Map") => Some(include_bytes!("fixtures/Map.csv")),
            Some("JournalEncounter") => Some(include_bytes!("fixtures/JournalEncounter.csv")),
            _ => None,
        };
        if let Some(bytes) = fixture {
            return Ok(bytes.to_vec());
        }
        let body = match table {
            None if url == WAGO_LATEST_BUILDS_URL => self.latest_builds,
            Some("SpellMisc") => SPELL_MISC,
            Some("ManifestInterfaceData") => MANIFEST,
            Some("SpellClassOptions") => SPELL_CLASS_OPTIONS,
            Some("SpellEffect") => SPELL_EFFECT,
            Some("TraitNode") => TRAIT_NODE,
            Some("TraitNodeXTraitNodeEntry") => NODE_X_ENTRY,
            Some("TraitNodeEntry") => NODE_ENTRY,
            Some("TraitDefinition") => DEFINITION,
            Some("TraitEdge") => TRAIT_EDGE,
            Some("SpellName") => SPELL_NAME,
            Some("Talent") => TALENT,
            Some("TalentTab") => TALENT_TAB,
            Some("SkillLineXTraitTree") => SKILL_LINE_X_TRAIT_TREE,
            Some("ChrSpecialization") => CHR_SPECIALIZATION,
            Some("Item") => ITEM,
            Some("ItemSparse") => ITEM_SPARSE,
            Some("ItemModifiedAppearance") => ITEM_MODIFIED_APPEARANCE,
            Some("ItemAppearance") => ITEM_APPEARANCE,
            Some("SpellItemEnchantment") => SPELL_ITEM_ENCHANTMENT,
            _ => return Err(not_found(url)),
        };
        Ok(body.as_bytes().to_vec())
    }
}

#[test]
fn forever_tables_come_from_the_latest_forever_build() {
    let wago = FakeWago::forever();

    let tables = forever_tables(&wago).unwrap();

    assert_eq!(tables.build, "1.60.1.70959");
    assert_eq!(
        tables.spells.icons.icon(5487),
        Some("ability_racial_bearform")
    );
    assert!(tables.classes.is_class_spell(5487));
    let feral = tables.talent_trees.spec_of([(1, 5)]).unwrap();
    assert_eq!(
        (feral.name.as_str(), feral.icon.as_str()),
        ("Feral Combat", "ability_racial_bearform")
    );
    assert_eq!(tables.talent_trees.class_of_spec(1484), Some(11));
    let druid = tables.talent_layouts.get(11).unwrap();
    let names: Vec<&str> = druid.trees.iter().map(|tree| tree.name.as_str()).collect();
    assert_eq!(names, ["Balance", "Feral Combat", "Restoration"]);
    assert_eq!(tables.gear.items.get(1001).unwrap().name, "Bark Helm");
    assert_eq!(tables.gear.enchants.get(1).unwrap().name, "Bark Polish");
    let asked = wago.asked.lock().unwrap();
    let tables_asked: Vec<&String> = asked
        .iter()
        .filter(|url| url.as_str() != WAGO_LATEST_BUILDS_URL)
        .collect();
    assert_eq!(tables_asked.len(), 19, "asked {asked:?}");
    for url in tables_asked {
        assert!(url.ends_with("/csv?build=1.60.1.70959"), "asked {url}");
    }
}

#[test]
fn retail_tables_come_from_the_live_build_while_a_newer_ptr_is_listed() {
    let wago = FakeWago::forever();

    let build = latest_build(&wago, RETAIL_PRODUCT).unwrap();
    let classes = download_spell_classes(&wago, &build).unwrap();
    let dungeons = download_dungeons(&wago, &build).unwrap();
    let map_art = download_map_art(&wago, &build).unwrap();

    assert_eq!(build, "12.1.5.70961");
    assert!(classes.is_class_spell(5487));
    assert!(!dungeons.is_empty());
    assert!(!map_art.maps.is_empty());
    let asked = wago.asked.lock().unwrap();
    for url in asked
        .iter()
        .filter(|url| url.as_str() != WAGO_LATEST_BUILDS_URL)
    {
        assert!(url.ends_with("/csv?build=12.1.5.70961"), "asked {url}");
    }
}

#[test]
fn a_latest_builds_answer_without_forever_is_an_error() {
    let wago = FakeWago::new(r#"{"wow":{"version":"12.1.5.70961"}}"#);

    let err = latest_build(&wago, FOREVER_PRODUCT).unwrap_err();

    assert!(matches!(err, DownloadError::NoBuild("wowf")), "got {err}");
}

#[test]
fn forever_item_names_come_from_every_hotfix_page() {
    let mut wago = FakeWago::forever();
    wago.hotfix_pages = vec![
        hotfix_page(2, &[(1002, 7, "Old Bark Boots"), (1002, 9, "Bark Boots")]),
        hotfix_page(2, &[(1001, 8, "Mossy Bark Helm"), (3001, 8, "Acorn Snack")]),
    ];
    *wago.failing_hotfix_requests.lock().unwrap() = 1;
    let mut tables = forever_tables(&wago).unwrap();

    let merged = merge_forever_item_hotfixes(&wago, &mut tables, &unhurried_crawl()).unwrap();

    assert_eq!(merged, 2, "item 3001 is no gear");
    assert_eq!(tables.gear.items.get(1001).unwrap().name, "Mossy Bark Helm");
    assert_eq!(tables.gear.items.get(1002).unwrap().name, "Bark Boots");
    let hotfix_requests = wago
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter(|url| url.starts_with(WAGO_HOTFIXES_URL))
        .count();
    assert_eq!(hotfix_requests, 3, "a failed page is asked again");
}

#[test]
fn a_hotfix_search_without_gear_is_an_error() {
    let mut wago = FakeWago::forever();
    wago.hotfix_pages = vec![hotfix_page(1, &[(3001, 8, "Acorn Snack")])];
    let mut tables = forever_tables(&wago).unwrap();

    let err = merge_forever_item_hotfixes(&wago, &mut tables, &unhurried_crawl()).unwrap_err();

    assert!(matches!(err, HotfixError::NoItems), "got {err}");
    assert_eq!(tables.gear.items.get(1001).unwrap().name, "Bark Helm");
}

#[test]
fn a_failing_hotfix_crawl_keeps_the_csv_item_names() {
    let wago = FakeWago::forever();
    *wago.failing_hotfix_requests.lock().unwrap() = usize::MAX;
    let mut tables = forever_tables(&wago).unwrap();

    let err = merge_forever_item_hotfixes(&wago, &mut tables, &unhurried_crawl()).unwrap_err();

    assert!(
        matches!(
            err,
            HotfixError::Page {
                page: 1,
                error: HotfixPageError::Fetch(FetchError::Transport { .. })
            }
        ),
        "got {err}"
    );
    assert_eq!(tables.gear.items.get(1001).unwrap().name, "Bark Helm");
    assert_eq!(tables.gear.items.get(1002), None);
}

#[test]
fn a_long_hotfix_search_is_read_page_by_page_once() {
    let mut wago = FakeWago::forever();
    wago.hotfix_pages = (1..=12)
        .map(|page| hotfix_page(12, &[(1002, page, &format!("Bark Boots {page}"))]))
        .collect();
    let mut tables = forever_tables(&wago).unwrap();

    merge_forever_item_hotfixes(&wago, &mut tables, &unhurried_crawl()).unwrap();

    assert_eq!(tables.gear.items.get(1002).unwrap().name, "Bark Boots 12");
    let mut pages: Vec<String> = wago
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter_map(|url| url.strip_prefix(&format!("{WAGO_HOTFIXES_URL}{HOTFIX_SEARCH}")))
        .map(str::to_string)
        .collect();
    pages.sort_by_key(|page| page.parse::<u32>().unwrap());
    let expected: Vec<String> = (1..=12).map(|page| page.to_string()).collect();
    assert_eq!(pages, expected);
}

#[test]
fn a_later_hotfix_page_that_never_answers_fails_the_crawl() {
    let mut wago = FakeWago::forever();
    wago.hotfix_pages = (0..12)
        .map(|_| hotfix_page(12, &[(1002, 9, "Bark Boots")]))
        .collect();
    wago.unanswered_hotfix_page = Some(9);
    let mut tables = forever_tables(&wago).unwrap();

    let err = merge_forever_item_hotfixes(&wago, &mut tables, &unhurried_crawl()).unwrap_err();

    assert!(
        matches!(
            err,
            HotfixError::Page {
                page: 9,
                error: HotfixPageError::Fetch(FetchError::Transport { .. })
            }
        ),
        "got {err}"
    );
    assert_eq!(tables.gear.items.get(1002), None);
}

#[test]
fn a_hotfix_crawl_past_its_deadline_keeps_the_csv_item_names() {
    let mut wago = FakeWago::forever();
    wago.hotfix_pages = vec![hotfix_page(1, &[(1002, 9, "Bark Boots")])];
    let mut tables = forever_tables(&wago).unwrap();

    let err =
        merge_forever_item_hotfixes(&wago, &mut tables, &crawl_until(Instant::now())).unwrap_err();

    assert!(matches!(err, HotfixError::OutOfTime(1)), "got {err}");
    assert_eq!(tables.gear.items.get(1002), None);
}
