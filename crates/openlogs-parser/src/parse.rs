use crate::combat::parse_combat;
use crate::event::{
    ChallengeModeEnd, ChallengeModeStart, CombatantInfo, CombatantStats, EncounterEnd,
    EncounterStart, Event, LogLine,
};
use crate::fields::Fields;
use crate::tokenize::{split_fields, split_line};
use crate::{ParseError, Timestamp};

const COMBATANT_GEAR_FIELD: usize = 28;

/// Parses one log line without its line terminator. `fields` is scratch space that callers
/// reuse across lines to avoid allocations.
pub fn parse_line<'a>(line: &'a str, fields: &mut Vec<&'a str>) -> Result<LogLine<'a>, ParseError> {
    let (timestamp, body) = split_line(line)?;
    let timestamp = Timestamp::parse(timestamp)?;
    split_fields(body, fields);
    let event = parse_event(&Fields::new(fields))?;
    Ok(LogLine { timestamp, event })
}

/// [`parse_line`] with its own scratch buffer, for tests and one-off lines.
pub fn parse(line: &str) -> Result<LogLine<'_>, ParseError> {
    parse_line(line, &mut Vec::new())
}

/// A `COMBATANT_INFO` line up to the end of its gear field, the last field [`CombatantInfo`]
/// reads; the whole line when it has no gear field.
pub fn combatant_info_through_gear(line: &str) -> &str {
    let Ok((_, body)) = split_line(line) else {
        return line;
    };
    let mut fields = Vec::new();
    split_fields(body, &mut fields);
    match fields.get(COMBATANT_GEAR_FIELD) {
        Some(gear) => &line[..gear.as_ptr() as usize - line.as_ptr() as usize + gear.len()],
        None => line,
    }
}

/// Reads only the timestamp and the event name, for callers that skip most lines.
pub fn parse_header(line: &str) -> Result<(Timestamp, &str), ParseError> {
    let (timestamp, body) = split_line(line)?;
    let name = body.split_once(',').map_or(body, |(name, _)| name);
    Ok((Timestamp::parse(timestamp)?, name))
}

fn parse_event<'a>(f: &Fields<'_, 'a>) -> Result<Event<'a>, ParseError> {
    Ok(match f.name {
        "COMBAT_LOG_VERSION" => Event::CombatLogVersion {
            version: f.num(1)?,
            advanced: f.flag(3)?,
            build: f.str(5)?,
            // Lenient: an odd project must not make the whole log unreadable.
            project_id: f.get(7).and_then(|id| id.parse().ok()),
        },
        "ZONE_CHANGE" => Event::ZoneChange {
            zone_id: f.num(1)?,
            name: f.str(2)?,
            difficulty: f.num(3)?,
        },
        "MAP_CHANGE" => Event::MapChange {
            ui_map_id: f.num(1)?,
            name: f.str(2)?,
            max_x: f.num(3)?,
            min_x: f.num(4)?,
            max_y: f.num(5)?,
            min_y: f.num(6)?,
        },
        "WORLD_MARKER_PLACED" => Event::WorldMarkerPlaced {
            instance_id: f.num(1)?,
            marker: f.num(2)?,
            x: f.num(3)?,
            y: f.num(4)?,
        },
        "WORLD_MARKER_REMOVED" => Event::WorldMarkerRemoved { marker: f.num(1)? },
        "ENCOUNTER_START" => Event::EncounterStart(EncounterStart {
            encounter_id: f.num(1)?,
            name: f.str(2)?,
            difficulty: f.num(3)?,
            group_size: f.num(4)?,
            instance_id: f.num(5)?,
        }),
        "ENCOUNTER_END" => Event::EncounterEnd(EncounterEnd {
            encounter_id: f.num(1)?,
            name: f.str(2)?,
            difficulty: f.num(3)?,
            group_size: f.num(4)?,
            success: f.flag(5)?,
            duration_ms: f.num(6)?,
        }),
        "CHALLENGE_MODE_START" => Event::ChallengeModeStart(ChallengeModeStart {
            zone_name: f.str(1)?,
            instance_id: f.num(2)?,
            challenge_mode_id: f.num(3)?,
            keystone_level: f.num(4)?,
            affixes: f.get(5).unwrap_or(""),
        }),
        "CHALLENGE_MODE_END" => Event::ChallengeModeEnd(ChallengeModeEnd {
            instance_id: f.num(1)?,
            success: f.flag(2)?,
            keystone_level: f.num(3)?,
            // Whole milliseconds in the format we know; a fractional value still reads.
            total_time_ms: f.num::<f64>(4)?.max(0.0).round() as u64,
        }),
        "COMBATANT_INFO" => Event::CombatantInfo(CombatantInfo {
            guid: f.str(1)?,
            faction: f.num(2)?,
            spec_id: f.num(25)?,
            talents: f.str(26).unwrap_or(""),
            stats: combatant_stats(f),
            gear: f.str(COMBATANT_GEAR_FIELD).unwrap_or(""),
        }),
        name => match parse_combat(f)? {
            Some(event) => Event::Combat(event),
            None => Event::Unhandled { name },
        },
    })
}

fn combatant_stats(f: &Fields) -> Option<CombatantStats> {
    let n = |index| f.num(index).ok();
    Some(CombatantStats {
        strength: n(3)?,
        agility: n(4)?,
        stamina: n(5)?,
        intellect: n(6)?,
        after_intellect: [n(7)?, n(8)?, n(9)?, n(10)?],
        crit: [n(11)?, n(12)?, n(13)?],
        speed: n(14)?,
        leech: n(15)?,
        haste: [n(16)?, n(17)?, n(18)?],
        avoidance: n(19)?,
        mastery: n(20)?,
        versatility: [n(21)?, n(22)?, n(23)?],
        armor: n(24)?,
    })
}
