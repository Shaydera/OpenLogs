use thiserror::Error;

use crate::csv_columns::{MissingColumn, column, field};

const QUALITY_TAG_START: &str = "|A:Professions-ChatIcon-Quality-";
const TAG_END: &str = "|a";

#[derive(Debug, Error)]
pub enum EnchantTableError {
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
}

/// An enchant's display name and the crafting quality tier its name is tagged with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnchantRow {
    pub id: u32,
    pub name: String,
    pub tier: Option<u8>,
}

/// Enchant ID → display name and crafting quality tier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnchantTable {
    rows: Vec<EnchantRow>,
}

impl EnchantTable {
    /// Builds the table from a wago.tools `SpellItemEnchantment` export. A name loses its quality
    /// tier tag, every unresolved `$` placeholder (`$k1`, `$i`, `$7593s1`, `${…}`), parentheses
    /// left without a word or number, and a leading `Enchant <slot> - `. An enchant whose name
    /// keeps no letter or digit is left out.
    pub fn from_csv(spell_item_enchantment: &[u8]) -> Result<Self, EnchantTableError> {
        let mut reader = csv::Reader::from_reader(spell_item_enchantment);
        let headers = reader.headers()?.clone();
        let id_col = column(&headers, "ID")?;
        let name_col = column(&headers, "Name_lang")?;
        let mut rows = Vec::new();
        for record in reader.records() {
            let record = record?;
            let (Some(id), Some(raw_name)) = (field::<u32>(&record, id_col), record.get(name_col))
            else {
                continue;
            };
            let (name, tier) = display_name(raw_name);
            if !name.is_empty() {
                rows.push(EnchantRow { id, name, tier });
            }
        }
        rows.sort_unstable_by_key(|row| row.id);
        Ok(Self { rows })
    }

    pub fn get(&self, id: u32) -> Option<EnchantRow> {
        let index = self.rows.binary_search_by_key(&id, |row| row.id).ok()?;
        Some(self.rows[index].clone())
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The enchants for the web app in ascending ID order; tier 0 is no tier.
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "ids": self.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            "names": self.rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            "tiers": self.rows.iter().map(|row| row.tier.unwrap_or(0)).collect::<Vec<_>>(),
        })
        .to_string()
    }
}

fn display_name(raw_name: &str) -> (String, Option<u8>) {
    let (untagged, tier) = without_quality_tag(raw_name);
    let cleaned = without_empty_parentheses(&without_placeholders(&untagged));
    let name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name
        .strip_prefix("Enchant ")
        .and_then(|rest| rest.split_once(" - "))
        .map_or(name.as_str(), |(_, enchant)| enchant);
    if !name.chars().any(char::is_alphanumeric) {
        return (String::new(), tier);
    }
    (name.to_string(), tier)
}

fn without_quality_tag(name: &str) -> (String, Option<u8>) {
    let Some(start) = name.find(QUALITY_TAG_START) else {
        return (name.to_string(), None);
    };
    let Some(length) = name[start..].find(TAG_END) else {
        return (name.to_string(), None);
    };
    let atlas = name[start + "|A:".len()..start + length]
        .split(':')
        .next()
        .unwrap_or_default();
    let tier = atlas
        .rsplit_once("Tier")
        .and_then(|(_, tier)| tier.parse().ok());
    let rest = &name[start + length + TAG_END.len()..];
    (format!("{}{rest}", &name[..start]), tier)
}

fn without_placeholders(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after_dollar = &rest[start + 1..];
        let length = placeholder_length(after_dollar);
        if length == 0 {
            out.push('$');
            rest = after_dollar;
            continue;
        }
        let after_placeholder = &after_dollar[length..];
        rest = after_placeholder
            .strip_prefix(' ')
            .unwrap_or(after_placeholder);
    }
    out.push_str(rest);
    out
}

// A placeholder is `[spell ID][@]<variable>[index]`, as in `$k1`, `$i`, `$7593s1` or
// `$@spelldesc1225951`; the word after it may follow without a space (`+$k1Haste`).
fn placeholder_length(after_dollar: &str) -> usize {
    if let Some(inner) = after_dollar.strip_prefix('{') {
        return inner.find('}').map_or(0, |end| end + 2);
    }
    let bytes = after_dollar.as_bytes();
    let count_from = |start: usize, keep: fn(&u8) -> bool| {
        start + bytes[start..].iter().take_while(|b| keep(b)).count()
    };
    let spell = count_from(0, u8::is_ascii_digit);
    let at = spell + usize::from(bytes.get(spell) == Some(&b'@'));
    let variable = count_from(at, u8::is_ascii_alphabetic);
    let index = if variable > at {
        count_from(variable, u8::is_ascii_digit)
    } else {
        variable
    };
    // A percent sign is the unit of the amount it follows: `+$7215s1% Mount Speed`.
    match index {
        0 => 0,
        _ => index + usize::from(bytes.get(index) == Some(&b'%')),
    }
}

fn without_empty_parentheses(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let inside = &rest[open + 1..];
        match inside.find(')') {
            Some(close)
                if !inside[..close]
                    .chars()
                    .any(|c| c.is_alphanumeric() || c == '(') =>
            {
                rest = &inside[close + 1..];
            }
            _ => {
                out.push('(');
                rest = inside;
            }
        }
    }
    out.push_str(rest);
    out
}
