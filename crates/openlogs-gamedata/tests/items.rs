//! Item names, quality and icons from made-up wago.tools exports and hotfix pages.

use openlogs_gamedata::{
    HotfixPageError, ItemCsvs, ItemRow, ItemTable, ItemTableError, MissingColumn, read_hotfix_page,
};

const MANIFEST: &str = "ID,FilePath,FileName\n\
9001,Interface\\ICONS\\,INV_Helm_Lantern.blp\n\
9003,Interface\\ICONS\\,INV_Pebble_Murky.blp\n\
9011,Interface\\ICONS\\,INV_Sword_Second.blp\n\
9012,Interface\\ICONS\\,INV_Sword_First.blp\n\
9013,Interface\\ICONS\\,INV_Helm_Appearance.blp\n";
const HOTFIX_PAGE: &[u8] = include_bytes!("fixtures/hotfixes.html");

fn csvs(item_sparse: &[u8]) -> ItemCsvs<'_> {
    ItemCsvs {
        item_sparse,
        item: include_bytes!("fixtures/Item.csv"),
        modified_appearance: include_bytes!("fixtures/ItemModifiedAppearance.csv"),
        appearance: include_bytes!("fixtures/ItemAppearance.csv"),
        manifest: MANIFEST.as_bytes(),
    }
}

fn table() -> ItemTable {
    ItemTable::from_csv(&csvs(include_bytes!("fixtures/ItemSparse.csv"))).unwrap()
}

fn row(id: u32, name: &str, quality: u8, icon: Option<&str>) -> ItemRow {
    ItemRow {
        id,
        name: name.to_string(),
        quality,
        icon: icon.map(str::to_string),
    }
}

#[test]
fn item_icon_falls_back_to_the_appearance_icon() {
    let table = table();
    assert_eq!(
        table.get(1002),
        Some(row(1002, "Driftwood Blade", 3, Some("inv_sword_first"))),
        "the appearance with the lowest OrderIndex gives the icon"
    );
    assert_eq!(
        table.get(1001).unwrap().icon.as_deref(),
        Some("inv_helm_lantern"),
        "the item's own icon wins over its appearance"
    );
}

#[test]
fn only_weapons_armour_and_gems_are_kept() {
    let table = table();
    assert_eq!(
        table.get(1001),
        Some(row(1001, "Brass Lantern Helm", 4, Some("inv_helm_lantern")))
    );
    assert_eq!(
        table.get(1003),
        Some(row(1003, "Murky Pebble", 2, Some("inv_pebble_murky")))
    );
    assert_eq!(table.get(1004), None, "a consumable");
    assert_eq!(table.get(1005), None, "a miscellaneous item");
    assert_eq!(table.len(), 3, "armour 1006 has no name yet");
}

#[test]
fn an_export_without_the_quality_column_is_an_error() {
    let missing = ItemTable::from_csv(&csvs(b"ID,Display_lang\n1001,Helm\n"));

    assert!(matches!(
        missing,
        Err(ItemTableError::MissingColumn(MissingColumn(
            "OverallQualityID"
        )))
    ));
}

#[test]
fn hotfix_rows_replace_csv_rows() {
    let mut table = table();

    let merged = table.merge_hotfixes([
        row(1002, "Tempered Driftwood Blade", 4, None),
        row(1006, "Owlfeather Boots", 3, None),
        row(1004, "Fizzing Tonic of Haste", 1, None),
    ]);

    assert_eq!(merged, 2, "the tonic is no gear");
    assert_eq!(
        table.get(1002),
        Some(row(
            1002,
            "Tempered Driftwood Blade",
            4,
            Some("inv_sword_first")
        )),
        "a hotfix row without an icon keeps the item's icon"
    );
    assert_eq!(
        table.get(1006),
        Some(row(1006, "Owlfeather Boots", 3, None))
    );
    assert_eq!(table.get(1004), None);
}

#[test]
fn the_web_table_lists_named_items_and_each_icon_once() {
    let mut table = table();
    table.merge_hotfixes([
        row(1006, "Owlfeather Boots", 3, None),
        row(1003, "Murky Pebble", 2, Some("inv_helm_lantern")),
    ]);

    let json: serde_json::Value = serde_json::from_str(&table.to_json()).unwrap();

    assert_eq!(
        json,
        serde_json::json!({
            "ids": [1001, 1002, 1003, 1006],
            "names": ["Brass Lantern Helm", "Driftwood Blade", "Murky Pebble", "Owlfeather Boots"],
            "quality": [4, 3, 2, 3],
            "icons": [0, 1, 0, -1],
            "iconNames": ["inv_helm_lantern", "inv_sword_first"],
        })
    );
}

#[test]
fn hotfix_page_rows_are_read_from_the_data_page() {
    let page = read_hotfix_page(HOTFIX_PAGE).unwrap();

    assert_eq!(page.last_page, 3);
    assert_eq!(page.rows.len(), 7);
    let blade = page.rows.iter().find(|row| row.push_id == 190).unwrap();
    assert_eq!(
        (
            blade.record_id,
            blade.status,
            blade.table_name.as_str(),
            blade.locale.as_str()
        ),
        (1002, 1, "ItemSparse", "enUS")
    );
    assert_eq!(
        blade.data.as_ref().unwrap()[1],
        "Ranger's Blade & Sheath",
        "HTML entities are decoded"
    );
    assert!(page.rows.iter().any(|row| row.data.is_none()));

    assert!(matches!(
        read_hotfix_page(b"<!DOCTYPE html><html><body>Too Many Requests</body></html>"),
        Err(HotfixPageError::NoDataPage)
    ));
}

#[test]
fn newest_push_wins_and_deleted_rows_are_skipped() {
    let page = read_hotfix_page(HOTFIX_PAGE).unwrap();

    let items = table().hotfix_items(page.rows);

    assert_eq!(
        items,
        vec![
            row(1002, "Ranger's Blade & Sheath", 3, None),
            row(1006, "Owlfeather Boots", 4, None),
        ],
        "the deDE row, the ItemSearchName row and a row of another layout give no name"
    );
}
