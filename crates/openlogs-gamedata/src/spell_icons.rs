use std::collections::HashMap;

use thiserror::Error;

use crate::csv_columns::{MissingColumn, column, field};

use crate::icon_name::{IconNames, icon_name_from_file, is_valid_icon_name};

#[derive(Debug, Error)]
pub enum SpellIconError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
}

/// Spell ID → zamimg icon name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpellIconTable {
    icons: HashMap<u32, String>,
}

impl SpellIconTable {
    /// Builds the table from wago.tools `SpellMisc` and `ManifestInterfaceData` CSV exports.
    pub fn from_csv(spell_misc: &[u8], manifest: &[u8]) -> Result<Self, SpellIconError> {
        Self::from_spell_misc(spell_misc, &read_icon_files(manifest)?)
    }

    pub(crate) fn from_spell_misc(
        spell_misc: &[u8],
        icon_files: &HashMap<u32, String>,
    ) -> Result<Self, SpellIconError> {
        let mut reader = csv::Reader::from_reader(spell_misc);
        let headers = reader.headers()?.clone();
        let spell_col = column(&headers, "SpellID")?;
        let icon_col = column(&headers, "SpellIconFileDataID")?;
        let difficulty_col = column(&headers, "DifficultyID")?;

        // Spell → (is default difficulty, file data ID); the default-difficulty row wins.
        let mut chosen: HashMap<u32, (bool, u32)> = HashMap::new();
        for record in reader.records() {
            let record = record?;
            let (Some(spell), Some(file_id)) = (
                field::<u32>(&record, spell_col),
                field::<u32>(&record, icon_col),
            ) else {
                continue;
            };
            if file_id == 0 {
                continue;
            }
            let is_default = field::<u32>(&record, difficulty_col) == Some(0);
            match chosen.get(&spell) {
                Some(&(true, _)) => {}
                Some(&(false, _)) if !is_default => {}
                _ => {
                    chosen.insert(spell, (is_default, file_id));
                }
            }
        }

        let icons = chosen
            .into_iter()
            .map(|(spell, (_, file_id))| (spell, icon_or_file_id(icon_files, file_id)))
            .collect();
        Ok(Self { icons })
    }

    pub fn icon(&self, spell_id: u32) -> Option<&str> {
        self.icons.get(&spell_id).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.icons.len()
    }

    pub fn is_empty(&self) -> bool {
        self.icons.is_empty()
    }

    /// The table for the web app: spell IDs in ascending order as differences to the previous
    /// ID, and for each spell the position of its icon in `names`.
    pub fn to_json(&self) -> String {
        let mut entries: Vec<_> = self.icons.iter().collect();
        entries.sort_unstable_by_key(|(id, _)| **id);
        let mut names = IconNames::default();
        let mut ids = Vec::with_capacity(entries.len());
        let mut icons = Vec::with_capacity(entries.len());
        let mut previous = 0;
        for (&id, name) in entries {
            ids.push(id - previous);
            previous = id;
            icons.push(names.position(name));
        }
        serde_json::json!({ "names": names.into_names(), "ids": ids, "icons": icons }).to_string()
    }
}

pub(crate) fn icon_or_file_id(icon_files: &HashMap<u32, String>, file_id: u32) -> String {
    icon_files
        .get(&file_id)
        .cloned()
        .unwrap_or_else(|| file_id.to_string())
}

/// File data ID → icon name for every file under `Interface\ICONS\` with a usable name.
pub(crate) fn read_icon_files(manifest: &[u8]) -> Result<HashMap<u32, String>, SpellIconError> {
    let mut reader = csv::Reader::from_reader(manifest);
    let headers = reader.headers()?.clone();
    let id_col = column(&headers, "ID")?;
    let path_col = column(&headers, "FilePath")?;
    let name_col = column(&headers, "FileName")?;
    let mut files = HashMap::new();
    for record in reader.records() {
        let record = record?;
        let is_icon = record
            .get(path_col)
            .is_some_and(|path| path.eq_ignore_ascii_case("Interface\\ICONS\\"));
        let id = field::<u32>(&record, id_col);
        if let (true, Some(id), Some(file)) = (is_icon, id, record.get(name_col)) {
            let name = icon_name_from_file(file);
            if is_valid_icon_name(&name) {
                files.insert(id, name);
            }
        }
    }
    Ok(files)
}
