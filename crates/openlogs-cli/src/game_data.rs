use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use openlogs_gamedata::{
    FOREVER_PRODUCT, ForeverTables, HotfixCrawl, HttpFetch, RETAIL_PRODUCT, RetailTables, Retry,
    Retrying, download_dungeons, download_forever_tables, download_map_art, download_retail_tables,
    download_spell_classes, latest_build, merge_forever_item_hotfixes,
};

/// Downloads the game data from wago.tools into the files the app loads from `game-data/`.
pub fn export(out_dir: &Path, skip_item_hotfixes: bool) -> Result<(), Box<dyn Error>> {
    let fetch = Retrying {
        inner: HttpFetch::for_bulk_data(),
        retry: Retry::DOWNLOADS,
    };
    let build = latest_build(&fetch, RETAIL_PRODUCT)?;
    let RetailTables {
        spells,
        gear,
        talent_layouts,
        boss_portraits: portraits,
    } = download_retail_tables(&fetch, &build)?;
    let spell_classes = download_spell_classes(&fetch, &build)?;
    let dungeons = download_dungeons(&fetch, &build)?;
    let map_art = download_map_art(&fetch, &build)?;
    let mut forever = download_forever_tables(&fetch, &latest_build(&fetch, FOREVER_PRODUCT)?)?;
    let item_hotfixes = if skip_item_hotfixes {
        0
    } else {
        merge_item_hotfixes(&mut forever)?
    };
    let fetched_unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();

    fs::create_dir_all(out_dir)?;
    fs::write(out_dir.join("spell-icons.json"), spells.icons.to_json())?;
    fs::write(
        out_dir.join("channel-spells.json"),
        spells.channels.to_json(),
    )?;
    fs::write(out_dir.join("spell-classes.json"), spell_classes.to_json())?;
    fs::write(out_dir.join("dungeons.json"), dungeons.to_json())?;
    fs::write(out_dir.join("boss-portraits.json"), portraits.to_json())?;
    fs::write(out_dir.join("map-art.json"), map_art.to_json())?;
    fs::write(out_dir.join("items.json"), gear.items.to_json())?;
    fs::write(out_dir.join("enchants.json"), gear.enchants.to_json())?;
    fs::write(
        out_dir.join("talent-layouts.json"),
        talent_layouts.to_json(),
    )?;
    let forever_dir = out_dir.join("forever");
    fs::create_dir_all(&forever_dir)?;
    fs::write(
        forever_dir.join("spell-icons.json"),
        forever.spells.icons.to_json(),
    )?;
    fs::write(
        forever_dir.join("channel-spells.json"),
        forever.spells.channels.to_json(),
    )?;
    fs::write(
        forever_dir.join("spell-classes.json"),
        forever.classes.to_json(),
    )?;
    fs::write(
        forever_dir.join("talent-trees.json"),
        forever.talent_trees.to_json(),
    )?;
    fs::write(forever_dir.join("items.json"), forever.gear.items.to_json())?;
    fs::write(
        forever_dir.join("enchants.json"),
        forever.gear.enchants.to_json(),
    )?;
    fs::write(
        forever_dir.join("talent-layouts.json"),
        forever.talent_layouts.to_json(),
    )?;
    // Written last: the app reads the tables only once the manifest names them.
    let manifest = serde_json::json!({
        "fetchedUnixMs": fetched_unix_ms,
        "build": build,
        "spellIcons": spells.icons.len(),
        "channelSpells": spells.channels.len(),
        "spellClasses": spell_classes.class_spell_count(),
        "dungeons": dungeons.len(),
        "bossPortraits": portraits.len(),
        "mapArt": map_art.maps.len(),
        "items": gear.items.len(),
        "enchants": gear.enchants.len(),
        "talentLayouts": talent_layouts.len(),
        "forever": {
            "build": forever.build,
            "spellIcons": forever.spells.icons.len(),
            "channelSpells": forever.spells.channels.len(),
            "spellClasses": forever.classes.class_spell_count(),
            "talentTrees": forever.talent_trees.len(),
            "talentLayouts": forever.talent_layouts.len(),
            "items": forever.gear.items.len(),
            "enchants": forever.gear.enchants.len(),
            "itemHotfixes": item_hotfixes,
        },
    });
    fs::write(out_dir.join("manifest.json"), manifest.to_string())?;
    println!(
        "Retail {}: {} spells, {} channel spells, {} class spells ({} crowd control), {} keys, {} boss portraits, {} maps, {} items, {} enchants and {} spec talent layouts written to {}",
        build,
        spells.icons.len(),
        spells.channels.len(),
        spell_classes.class_spell_count(),
        spell_classes.crowd_control_count(),
        dungeons.len(),
        portraits.len(),
        map_art.maps.len(),
        gear.items.len(),
        gear.enchants.len(),
        talent_layouts.len(),
        out_dir.display()
    );
    println!(
        "Forever {}: {} spells, {} channel spells, {} class spells, {} talent trees, {} class talent layouts, {} items ({} from hotfixes) and {} enchants written to {}",
        forever.build,
        forever.spells.icons.len(),
        forever.spells.channels.len(),
        forever.classes.class_spell_count(),
        forever.talent_trees.len(),
        forever.talent_layouts.len(),
        forever.gear.items.len(),
        item_hotfixes,
        forever.gear.enchants.len(),
        forever_dir.display()
    );
    Ok(())
}

fn merge_item_hotfixes(forever: &mut ForeverTables) -> Result<usize, String> {
    let pages = HttpFetch::for_web_pages();
    merge_forever_item_hotfixes(&pages, forever, &HotfixCrawl::from_now()).map_err(|err| {
        format!(
            "Forever item hotfixes could not be read: {err}; export again, or pass --skip-item-hotfixes to name the items from the ItemSparse export only"
        )
    })
}
