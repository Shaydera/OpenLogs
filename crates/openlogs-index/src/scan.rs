use std::fs::File;
use std::path::Path;

use openlogs_parser::{Lines, RawLine, parse_header, parse_line};

use crate::builder::{IndexBuilder, LineSpan};
use crate::model::{BEAR_FORMS, LogIndex};

/// Events that matter to the index even outside fights. Mythic+ runs start, end and list
/// their players between boss pulls.
const META_EVENTS: [&str; 9] = [
    "COMBAT_LOG_VERSION",
    "ENCOUNTER_START",
    "ZONE_CHANGE",
    "CHALLENGE_MODE_START",
    "CHALLENGE_MODE_END",
    "COMBATANT_INFO",
    "WORLD_MARKER_PLACED",
    "WORLD_MARKER_REMOVED",
    "MAP_CHANGE",
];

/// Events that start and end combat pulls outside boss pulls. `_SUPPORT` copies repeat hits
/// already logged, and environmental damage has no enemy.
const COMBAT_PULL_EVENTS: [&str; 15] = [
    "SWING_DAMAGE",
    "SWING_DAMAGE_LANDED",
    "SWING_MISSED",
    "RANGE_DAMAGE",
    "RANGE_MISSED",
    "SPELL_DAMAGE",
    "SPELL_MISSED",
    "SPELL_PERIODIC_DAMAGE",
    "SPELL_PERIODIC_MISSED",
    "SPELL_BUILDING_DAMAGE",
    "SPELL_BUILDING_MISSED",
    "DAMAGE_SHIELD",
    "DAMAGE_SHIELD_MISSED",
    "DAMAGE_SPLIT",
    "UNIT_DIED",
];

/// Entering or leaving a bear form, which a pull begun later inherits.
fn is_bear_form_line(name: &str, text: &str) -> bool {
    matches!(name, "SPELL_AURA_APPLIED" | "SPELL_AURA_REMOVED")
        && BEAR_FORMS
            .iter()
            .any(|spell| text.contains(&format!(",{spell},")))
}

/// A longer line is no combat log line. It counts as broken instead of being kept, which bounds
/// the memory a wrong file (a video, an archive) can take.
const MAX_LINE_BYTES: u64 = 1 << 20;

/// Indexes a log that arrives in chunks of any size, e.g. while streaming a file. Lines
/// outside boss pulls other than meta and combat pull events are only read up to their event
/// name, which keeps indexing fast on trash-heavy logs.
#[derive(Clone, Default)]
pub struct Indexer {
    builder: IndexBuilder,
    partial_line: Vec<u8>,
    partial_len: u64,
    offset: u64,
}

impl Indexer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Indexes the complete lines in `chunk` and keeps a trailing partial line for the
    /// next chunk.
    pub fn feed(&mut self, chunk: &[u8]) {
        let Some(last_newline) = chunk.iter().rposition(|&b| b == b'\n') else {
            self.keep_partial(chunk);
            return;
        };
        let (mut complete, rest) = chunk.split_at(last_newline + 1);
        if self.partial_len > 0 {
            let line_end = complete
                .iter()
                .position(|&b| b == b'\n')
                .map_or(0, |i| i + 1);
            self.keep_partial(&complete[..line_end]);
            self.push_partial();
            complete = &complete[line_end..];
        }
        self.push_lines(complete);
        self.keep_partial(rest);
    }

    pub fn finish(mut self) -> LogIndex {
        self.push_partial();
        self.builder.finish()
    }

    /// The index of everything fed so far, the open pull and run ended as incomplete and a
    /// trailing partial line counted as a line. Feeding can go on afterwards.
    pub fn snapshot(&self) -> LogIndex {
        self.clone().finish()
    }

    /// The closed pulls of everything fed so far, with the open and the left run as provisional
    /// entries; see [`IndexBuilder::settled`]. A trailing partial line is ignored.
    pub fn settled_index(&self, settle_ms: Option<i64>) -> LogIndex {
        self.builder.settled(settle_ms)
    }

    fn keep_partial(&mut self, bytes: &[u8]) {
        self.partial_len += bytes.len() as u64;
        if self.partial_len <= MAX_LINE_BYTES {
            self.partial_line.extend_from_slice(bytes);
        } else {
            self.partial_line.clear();
        }
    }

    fn push_partial(&mut self) {
        if self.partial_len > MAX_LINE_BYTES {
            let offset = self.offset;
            self.offset += self.partial_len;
            self.builder.push_broken(
                LineSpan {
                    offset,
                    next_offset: self.offset,
                },
                None,
            );
        } else {
            let line = std::mem::take(&mut self.partial_line);
            self.push_lines(&line);
            self.partial_line = line;
            self.partial_line.clear();
        }
        self.partial_len = 0;
    }

    fn push_lines(&mut self, data: &[u8]) {
        let mut fields = Vec::with_capacity(64);
        for raw in Lines::new(data) {
            self.push_line(raw, &mut fields);
        }
        self.offset += data.len() as u64;
    }

    fn push_line<'a>(&mut self, raw: RawLine<'a>, fields: &mut Vec<&'a str>) {
        if raw.bytes.is_empty() {
            return;
        }
        let span = LineSpan {
            offset: self.offset + raw.offset,
            next_offset: self.offset + raw.next_offset,
        };
        let Ok(text) = raw.text() else {
            self.builder.push_broken(span, None);
            return;
        };
        if !self.builder.in_fight() {
            match parse_header(text) {
                Ok((timestamp, name))
                    if !META_EVENTS.contains(&name) && !COMBAT_PULL_EVENTS.contains(&name) =>
                {
                    if self.builder.tracks_bear_forms()
                        && is_bear_form_line(name, text)
                        && let Ok(line) = parse_line(text, fields)
                    {
                        self.builder.note_bear_form_line(&line);
                    }
                    self.builder.push_skipped(span, timestamp);
                    return;
                }
                Ok(_) => {}
                Err(_) => {
                    self.builder.push_broken(span, None);
                    return;
                }
            }
        }
        match parse_line(text, fields) {
            Ok(line) => self.builder.push(span, text, &line),
            Err(_) => {
                let event = parse_header(text).ok().map(|(_, name)| name);
                self.builder.push_broken(span, event);
            }
        }
    }
}

/// Indexes a complete log held in memory.
pub fn index_bytes(data: &[u8]) -> LogIndex {
    let mut indexer = Indexer::new();
    indexer.feed(data);
    indexer.finish()
}

/// Memory-maps and indexes a log file.
pub fn index_file(path: &Path) -> std::io::Result<LogIndex> {
    Ok(map_log(path)?.map_or_else(LogIndex::empty, |map| index_bytes(&map)))
}

/// Memory-maps a log file; `None` for an empty file, which cannot be mapped.
pub fn map_log(path: &Path) -> std::io::Result<Option<memmap2::Mmap>> {
    let file = File::open(path)?;
    if file.metadata()?.len() == 0 {
        return Ok(None);
    }
    // SAFETY: the map is read-only. WoW only appends to the log, which leaves the mapped
    // prefix intact. Truncating the file while it is mapped is undefined behaviour, which
    // we accept for a local single-user tool.
    Ok(Some(unsafe { memmap2::Mmap::map(&file)? }))
}
