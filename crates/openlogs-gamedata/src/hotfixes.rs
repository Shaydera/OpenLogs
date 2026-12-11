use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use crate::fetch::FetchError;

const DATA_PAGE_ATTRIBUTE: &str = "data-page=\"";
const LIVE_STATUS: i64 = 1;

#[derive(Debug, Error)]
pub enum HotfixPageError {
    #[error("download failed: {0}")]
    Fetch(FetchError),
    #[error("the page has no data-page attribute")]
    NoDataPage,
    #[error("the data-page JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
}

/// One page of the wago.tools hotfix list.
#[derive(Debug, Clone, PartialEq)]
pub struct HotfixPage {
    pub rows: Vec<HotfixRow>,
    pub last_page: u32,
}

/// A pushed hotfix record; `data` holds the record's fields, or nothing for a deleted record.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HotfixRow {
    pub push_id: u64,
    pub record_id: u32,
    pub status: i64,
    pub table_name: String,
    pub locale: String,
    pub data: Option<Vec<Value>>,
}

#[derive(Deserialize)]
struct InertiaPage {
    props: Props,
}

#[derive(Deserialize)]
struct Props {
    hotfixes: Paginator,
}

#[derive(Deserialize)]
struct Paginator {
    data: Vec<HotfixRow>,
    last_page: u32,
}

/// Reads the hotfix rows a wago.tools hotfix page embeds in its `data-page` attribute.
pub fn read_hotfix_page(html: &[u8]) -> Result<HotfixPage, HotfixPageError> {
    let html = String::from_utf8_lossy(html);
    let start = html
        .find(DATA_PAGE_ATTRIBUTE)
        .ok_or(HotfixPageError::NoDataPage)?
        + DATA_PAGE_ATTRIBUTE.len();
    let length = html[start..].find('"').ok_or(HotfixPageError::NoDataPage)?;
    let page: InertiaPage = serde_json::from_str(&unescape_html(&html[start..start + length]))?;
    Ok(HotfixPage {
        rows: page.props.hotfixes.data,
        last_page: page.props.hotfixes.last_page,
    })
}

pub(crate) fn newest_live_records(
    rows: impl IntoIterator<Item = HotfixRow>,
    table: &str,
) -> HashMap<u32, Vec<Value>> {
    let mut newest: HashMap<u32, (u64, Vec<Value>)> = HashMap::new();
    for row in rows {
        if row.status != LIVE_STATUS
            || row.locale != "enUS"
            || !row.table_name.eq_ignore_ascii_case(table)
        {
            continue;
        }
        let Some(data) = row.data else {
            continue;
        };
        match newest.entry(row.record_id) {
            Entry::Occupied(entry) if entry.get().0 >= row.push_id => {}
            Entry::Occupied(mut entry) => {
                entry.insert((row.push_id, data));
            }
            Entry::Vacant(entry) => {
                entry.insert((row.push_id, data));
            }
        }
    }
    newest
        .into_iter()
        .map(|(record, (_, data))| (record, data))
        .collect()
}

fn unescape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let entity = rest
            .find(';')
            .filter(|&end| end <= 8)
            .and_then(|end| Some((decode_entity(&rest[1..end])?, end)));
        match entity {
            Some((decoded, end)) => {
                out.push(decoded);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(name: &str) -> Option<char> {
    match name {
        "quot" => Some('"'),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        _ => char::from_u32(name.strip_prefix('#')?.parse().ok()?),
    }
}
