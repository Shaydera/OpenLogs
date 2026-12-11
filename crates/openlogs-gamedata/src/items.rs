use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use thiserror::Error;

use crate::csv_columns::{MissingColumn, column, field};
use crate::hotfixes::{HotfixRow, newest_live_records};
use crate::icon_name::IconNames;
use crate::spell_icons::{SpellIconError, icon_or_file_id, read_icon_files};

const WEAPON_CLASS: u32 = 2;
const GEM_CLASS: u32 = 3;
const ARMOUR_CLASS: u32 = 4;

#[derive(Debug, Error)]
pub enum ItemTableError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
    #[error("{0}")]
    Icons(#[from] SpellIconError),
}

/// The wago.tools exports the item table is read from.
pub struct ItemCsvs<'a> {
    pub item_sparse: &'a [u8],
    pub item: &'a [u8],
    pub modified_appearance: &'a [u8],
    pub appearance: &'a [u8],
    pub manifest: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    pub id: u32,
    pub name: String,
    pub quality: u8,
    pub icon: Option<String>,
}

/// Weapons, armour and gems: name, quality and icon by item ID. An item without a name yet
/// (a hotfix may still name it) is left out of every lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemTable {
    ids: Vec<u32>,
    names: Vec<String>,
    quality: Vec<u8>,
    icons: Vec<Option<String>>,
    sparse_layout: SparseLayout,
}

// A hotfix row's `ItemSparse` record is a JSON array in which the `<column>_<n>` columns of the
// CSV export form one nested array, so its positions differ from the CSV column indexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SparseLayout {
    fields: usize,
    name: usize,
    quality: usize,
}

impl ItemTable {
    pub fn from_csv(csvs: &ItemCsvs<'_>) -> Result<Self, ItemTableError> {
        let icon_files = read_icon_files(csvs.manifest)?;
        let gear = gear_icon_files(csvs.item)?;
        let appearance_icons =
            appearance_icon_files(csvs.modified_appearance, csvs.appearance, |item| {
                gear.get(&item) == Some(&0)
            })?;
        let ItemSparse {
            layout: sparse_layout,
            mut names,
        } = read_item_sparse(csvs.item_sparse)?;

        let mut table = Self {
            ids: Vec::with_capacity(gear.len()),
            names: Vec::with_capacity(gear.len()),
            quality: Vec::with_capacity(gear.len()),
            icons: Vec::with_capacity(gear.len()),
            sparse_layout,
        };
        for (id, own_icon) in gear {
            let icon_file = match own_icon {
                0 => appearance_icons.get(&id).copied().unwrap_or(0),
                file => file,
            };
            let (name, quality) = names.remove(&id).unwrap_or_default();
            table.ids.push(id);
            table.names.push(name);
            table.quality.push(quality);
            table
                .icons
                .push((icon_file != 0).then(|| icon_or_file_id(&icon_files, icon_file)));
        }
        Ok(table)
    }

    /// The named items of the live enUS `ItemSparse` hotfix rows, each from its newest push, read
    /// in the record layout of the `ItemSparse` export this table was built from.
    pub fn hotfix_items(&self, rows: impl IntoIterator<Item = HotfixRow>) -> Vec<ItemRow> {
        let layout = self.sparse_layout;
        let mut items: Vec<ItemRow> = newest_live_records(rows, "ItemSparse")
            .into_iter()
            .filter_map(|(id, data)| {
                if data.len() != layout.fields {
                    return None;
                }
                let name = data[layout.name].as_str().filter(|name| !name.is_empty())?;
                Some(ItemRow {
                    id,
                    name: name.to_string(),
                    quality: quality_value(&data[layout.quality])?,
                    icon: None,
                })
            })
            .collect();
        items.sort_unstable_by_key(|item| item.id);
        items
    }

    /// Hotfix rows win over CSV rows of the same ID; a row without an icon keeps the item's icon.
    /// Rows of items that are no weapon, armour or gem are ignored. Returns the rows merged.
    pub fn merge_hotfixes(&mut self, rows: impl IntoIterator<Item = ItemRow>) -> usize {
        let mut merged = 0;
        for row in rows {
            let Ok(index) = self.ids.binary_search(&row.id) else {
                continue;
            };
            self.names[index] = row.name;
            self.quality[index] = row.quality;
            if row.icon.is_some() {
                self.icons[index] = row.icon;
            }
            merged += 1;
        }
        merged
    }

    pub fn get(&self, id: u32) -> Option<ItemRow> {
        let index = self.ids.binary_search(&id).ok()?;
        let name = &self.names[index];
        (!name.is_empty()).then(|| ItemRow {
            id,
            name: name.clone(),
            quality: self.quality[index],
            icon: self.icons[index].clone(),
        })
    }

    pub fn len(&self) -> usize {
        self.names.iter().filter(|name| !name.is_empty()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The named items for the web app in ascending ID order; each item's icon is a position in
    /// `iconNames`, or -1 for none.
    pub fn to_json(&self) -> String {
        let mut ids = Vec::new();
        let mut names = Vec::new();
        let mut quality = Vec::new();
        let mut icons = Vec::new();
        let mut icon_names = IconNames::default();
        for (index, name) in self.names.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            ids.push(self.ids[index]);
            names.push(name);
            quality.push(self.quality[index]);
            icons.push(
                self.icons[index]
                    .as_deref()
                    .map_or(-1, |icon| icon_names.position(icon) as i64),
            );
        }
        serde_json::json!({
            "ids": ids,
            "names": names,
            "quality": quality,
            "icons": icons,
            "iconNames": icon_names.into_names(),
        })
        .to_string()
    }
}

fn gear_icon_files(item: &[u8]) -> Result<BTreeMap<u32, u32>, ItemTableError> {
    let mut reader = csv::Reader::from_reader(item);
    let headers = reader.headers()?.clone();
    let id_col = column(&headers, "ID")?;
    let class_col = column(&headers, "ClassID")?;
    let icon_col = column(&headers, "IconFileDataID")?;
    let mut gear = BTreeMap::new();
    for record in reader.records() {
        let record = record?;
        let (Some(id), Some(class), Some(icon)) = (
            field::<u32>(&record, id_col),
            field::<u32>(&record, class_col),
            field::<u32>(&record, icon_col),
        ) else {
            continue;
        };
        if matches!(class, WEAPON_CLASS | GEM_CLASS | ARMOUR_CLASS) {
            gear.insert(id, icon);
        }
    }
    Ok(gear)
}

fn appearance_icon_files(
    modified_appearance: &[u8],
    appearance: &[u8],
    needs_icon: impl Fn(u32) -> bool,
) -> Result<HashMap<u32, u32>, ItemTableError> {
    let mut reader = csv::Reader::from_reader(modified_appearance);
    let headers = reader.headers()?.clone();
    let id_col = column(&headers, "ID")?;
    let item_col = column(&headers, "ItemID")?;
    let appearance_col = column(&headers, "ItemAppearanceID")?;
    let order_col = column(&headers, "OrderIndex")?;
    let mut first: HashMap<u32, ((i64, u32), u32)> = HashMap::new();
    for record in reader.records() {
        let record = record?;
        let (Some(id), Some(item), Some(appearance), Some(order)) = (
            field::<u32>(&record, id_col),
            field::<u32>(&record, item_col),
            field::<u32>(&record, appearance_col),
            field::<i64>(&record, order_col),
        ) else {
            continue;
        };
        if !needs_icon(item) {
            continue;
        }
        let rank = (order, id);
        first
            .entry(item)
            .and_modify(|best| {
                if rank < best.0 {
                    *best = (rank, appearance);
                }
            })
            .or_insert((rank, appearance));
    }

    let mut reader = csv::Reader::from_reader(appearance);
    let headers = reader.headers()?.clone();
    let id_col = column(&headers, "ID")?;
    let icon_col = column(&headers, "DefaultIconFileDataID")?;
    let mut appearance_icons = HashMap::new();
    for record in reader.records() {
        let record = record?;
        if let (Some(id), Some(icon)) = (
            field::<u32>(&record, id_col),
            field::<u32>(&record, icon_col),
        ) {
            appearance_icons.insert(id, icon);
        }
    }

    Ok(first
        .into_iter()
        .filter_map(|(item, (_, appearance))| Some((item, *appearance_icons.get(&appearance)?)))
        .collect())
}

struct ItemSparse {
    layout: SparseLayout,
    names: HashMap<u32, (String, u8)>,
}

fn read_item_sparse(item_sparse: &[u8]) -> Result<ItemSparse, ItemTableError> {
    let mut reader = csv::Reader::from_reader(item_sparse);
    let headers = reader.headers()?.clone();
    let id_col = column(&headers, "ID")?;
    let name_col = column(&headers, "Display_lang")?;
    let quality_col = column(&headers, "OverallQualityID")?;
    let record_fields = record_fields(&headers);
    let layout = SparseLayout {
        fields: record_fields.last().map_or(0, |last| last + 1),
        name: record_fields[name_col],
        quality: record_fields[quality_col],
    };
    let mut names = HashMap::new();
    for record in reader.records() {
        let record = record?;
        let (Some(id), Some(name), Some(quality)) = (
            field::<u32>(&record, id_col),
            record.get(name_col),
            field::<u8>(&record, quality_col),
        ) else {
            continue;
        };
        names.insert(id, (name.to_string(), quality));
    }
    Ok(ItemSparse { layout, names })
}

fn record_fields(headers: &csv::StringRecord) -> Vec<usize> {
    let mut fields = Vec::with_capacity(headers.len());
    let mut previous_array: Option<&str> = None;
    let mut count = 0;
    for header in headers {
        let array = array_column(header);
        if array.is_none() || array != previous_array {
            count += 1;
        }
        fields.push(count - 1);
        previous_array = array;
    }
    fields
}

fn array_column(header: &str) -> Option<&str> {
    let (name, index) = header.rsplit_once('_')?;
    (!index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())).then_some(name)
}

fn quality_value(value: &Value) -> Option<u8> {
    let quality = value.as_u64().or_else(|| value.as_str()?.parse().ok())?;
    u8::try_from(quality).ok()
}
