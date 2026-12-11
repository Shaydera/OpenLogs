use openlogs_parser::{
    ChallengeModeEnd, ChallengeModeStart, CombatantInfo, CombatantStats, EncounterEnd,
    EncounterStart, Event, GearSlot, ParseError, TalentPick, Timestamp,
    combatant_info_through_gear, parse, parse_header,
};

fn event(line: &str) -> Event<'_> {
    parse(line).unwrap().event
}

#[test]
fn parses_log_encounter_and_key_events() {
    for (line, expected) in [
        (
            "10/7/2026 18:58:23.0202  COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,12.1.0,PROJECT_ID,1",
            Event::CombatLogVersion {
                version: 22,
                advanced: true,
                build: "12.1.0",
                project_id: Some(1),
            },
        ),
        (
            "10/7/2026 18:58:23.0202  COMBAT_LOG_VERSION,9,ADVANCED_LOG_ENABLED,0,BUILD_VERSION,8.3.0",
            Event::CombatLogVersion {
                version: 9,
                advanced: false,
                build: "8.3.0",
                project_id: None,
            },
        ),
        (
            "10/7/2026 18:58:23.0202  COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.60.1,PROJECT_ID,",
            Event::CombatLogVersion {
                version: 22,
                advanced: true,
                build: "1.60.1",
                project_id: None,
            },
        ),
        (
            r#"10/7/2026 18:58:23.0202  ZONE_CHANGE,3004,"The Venomous Abyss",15"#,
            Event::ZoneChange {
                zone_id: 3004,
                name: "The Venomous Abyss",
                difficulty: 15,
            },
        ),
        (
            r#"10/7/2026 19:03:02.0762  ENCOUNTER_START,3492,"Ula'tek",15,23,3004"#,
            Event::EncounterStart(EncounterStart {
                encounter_id: 3492,
                name: "Ula'tek",
                difficulty: 15,
                group_size: 23,
                instance_id: 3004,
            }),
        ),
        (
            r#"10/7/2026 19:11:00.6882  ENCOUNTER_END,3492,"Ula'tek",15,23,1,478610"#,
            Event::EncounterEnd(EncounterEnd {
                encounter_id: 3492,
                name: "Ula'tek",
                difficulty: 15,
                group_size: 23,
                success: true,
                duration_ms: 478_610,
            }),
        ),
        // Unknown difficulty 233 and a 19 ms pull, both seen in real logs.
        (
            r#"10/7/2026 19:15:16.4292  ENCOUNTER_END,3379,"Nymrissa Wavecaller",233,16,0,19"#,
            Event::EncounterEnd(EncounterEnd {
                encounter_id: 3379,
                name: "Nymrissa Wavecaller",
                difficulty: 233,
                group_size: 16,
                success: false,
                duration_ms: 19,
            }),
        ),
        (
            r#"10/8/2026 20:00:00.0000  CHALLENGE_MODE_START,"Priory of the Sacred Flame",2649,499,12,[10,147,9]"#,
            Event::ChallengeModeStart(ChallengeModeStart {
                zone_name: "Priory of the Sacred Flame",
                instance_id: 2649,
                challenge_mode_id: 499,
                keystone_level: 12,
                affixes: "[10,147,9]",
            }),
        ),
        (
            "10/8/2026 20:31:00.0000  CHALLENGE_MODE_END,2649,1,12,1859624",
            Event::ChallengeModeEnd(ChallengeModeEnd {
                instance_id: 2649,
                success: true,
                keystone_level: 12,
                total_time_ms: 1_859_624,
            }),
        ),
        // Newer patches append fields and may write the time with a fraction.
        (
            "10/8/2026 20:41:00.0000  CHALLENGE_MODE_END,2649,0,12,2459624.0,0.0,2620.0",
            Event::ChallengeModeEnd(ChallengeModeEnd {
                instance_id: 2649,
                success: false,
                keystone_level: 12,
                total_time_ms: 2_459_624,
            }),
        ),
    ] {
        let parsed = parse(line).unwrap();
        assert_eq!(parsed.event, expected, "{line}");
        assert_eq!(
            Some(parsed.timestamp),
            line.split_once("  ")
                .and_then(|(timestamp, _)| Timestamp::parse(timestamp).ok())
        );
    }
}

fn combatant_info(line: &str) -> CombatantInfo<'_> {
    match event(line) {
        Event::CombatantInfo(info) => info,
        other => panic!("not combatant info: {other:?}"),
    }
}

#[test]
fn combatant_info_from_a_real_log() {
    let info = combatant_info(include_str!("fixtures/combatant_info.txt").trim_end());
    assert_eq!(
        (info.guid, info.faction, info.spec_id),
        ("Player-4101-0EE857C6", 1, 71)
    );
}

#[test]
fn combatant_info_reads_the_talents() {
    let line = include_str!("fixtures/combatant_info_forever.txt").trim_end();
    let talents: Vec<(u32, u32)> = combatant_info(line).talents().collect();
    assert_eq!(talents.len(), 21);
    assert_eq!(talents[..2], [(105722, 5), (105708, 3)]);
    assert_eq!(talents.iter().map(|&(_, rank)| rank).sum::<u32>(), 51);

    let without_talents = &line[..line.find(",[").unwrap()];
    let info = combatant_info(without_talents);
    assert_eq!(info.spec_id, 1488);
    assert_eq!(info.talents().count(), 0);
}

#[test]
fn affix_ids_of_a_key_start() {
    for (line, affixes) in [
        (
            r#"10/8/2026 20:00:00.0000  CHALLENGE_MODE_START,"Priory of the Sacred Flame",2649,499,12,[10,147,9]"#,
            vec![10, 147, 9],
        ),
        (
            r#"10/8/2026 20:00:00.0000  CHALLENGE_MODE_START,"Priory of the Sacred Flame",2649,499,2,[]"#,
            vec![],
        ),
        (
            r#"10/8/2026 20:00:00.0000  CHALLENGE_MODE_START,"Priory of the Sacred Flame",2649,499,2"#,
            vec![],
        ),
    ] {
        let Event::ChallengeModeStart(start) = event(line) else {
            panic!("not a key start: {line}");
        };
        assert_eq!(start.affix_ids(), affixes, "{line}");
    }
}

#[test]
fn parses_world_marker_placed_and_removed() {
    assert_eq!(
        event("10/7/2026 18:58:24.0242  WORLD_MARKER_PLACED,3004,1,1525.40,11.09"),
        Event::WorldMarkerPlaced {
            instance_id: 3004,
            marker: 1,
            x: 1525.40,
            y: 11.09
        }
    );
    assert_eq!(
        event("10/7/2026 18:58:30.0000  WORLD_MARKER_REMOVED,1"),
        Event::WorldMarkerRemoved { marker: 1 }
    );
}

#[test]
fn parses_map_change() {
    assert_eq!(
        event(
            r#"10/7/2026 18:58:24.0242  MAP_CHANGE,2608,"The Venomous Abyss",885.000000,265.000000,127.500000,-802.500000"#
        ),
        Event::MapChange {
            ui_map_id: 2608,
            name: "The Venomous Abyss",
            max_x: 885.0,
            min_x: 265.0,
            max_y: 127.5,
            min_y: -802.5,
        }
    );
}

#[test]
fn unmodelled_events_are_unhandled() {
    for (line, name) in [
        (
            "9/6/2026 14:18:06.2502  STAGGER_CLEAR,Player-4104-0F71DD92,94.733131",
            "STAGGER_CLEAR",
        ),
        (
            r#"10/7/2026 19:05:17.7982  EMOTE,Vehicle-0-3892-3004-1387-257758-00004679D4,"Ula'tek",0000000000000000,nil,|TInterface\ICONS\INV_Misc_Organ_02.blp:20|t Ula'tek rages and exposes her |cFFFF0000|Hspell:1299526|h[Venomous Heart]|h|r!"#,
            "EMOTE",
        ),
        (
            r#"10/7/2026 19:03:03.1762  SPELL_EXTRA_ATTACKS,Player-4101-2E0D6EAA,"Elowyn-Emberfall-EU",0x514,0x80000000,Player-4101-2E0D6EAA,"Elowyn-Emberfall-EU",0x514,0x80000000,465661,"Skyfury",0x1,1"#,
            "SPELL_EXTRA_ATTACKS",
        ),
    ] {
        assert_eq!(event(line), Event::Unhandled { name });
    }
}

#[test]
fn parse_header_reads_only_timestamp_and_name() {
    let (timestamp, name) =
        parse_header("10/7/2026 19:03:02.2242  SPELL_DAMAGE,Player-4101-ACCA502A,broken").unwrap();
    assert_eq!(
        timestamp,
        Timestamp::parse("10/7/2026 19:03:02.2242").unwrap()
    );
    assert_eq!(name, "SPELL_DAMAGE");
}

#[test]
fn malformed_lines_report_why() {
    let missing = |event: &str, index| ParseError::MissingField {
        event: event.into(),
        index,
    };
    for (line, expected) in [
        ("garbage", ParseError::MissingSeparator),
        (
            "99/99/2026 19:03:02.0762  ZONE_CHANGE,1,\"x\",1",
            ParseError::InvalidTimestamp("99/99/2026 19:03:02.0762".into()),
        ),
        (
            r#"10/7/2026 19:03:02.0762  ENCOUNTER_START,abc,"Ula'tek",15,23,3004"#,
            ParseError::InvalidField {
                event: "ENCOUNTER_START".into(),
                index: 1,
                value: "abc".into(),
            },
        ),
        (
            "10/7/2026 19:11:00.6882  ENCOUNTER_END,3492",
            missing("ENCOUNTER_END", 2),
        ),
        (
            r#"10/8/2026 20:00:00.0000  CHALLENGE_MODE_START,"Priory of the Sacred Flame",2649"#,
            missing("CHALLENGE_MODE_START", 3),
        ),
        (
            "10/8/2026 20:31:00.0000  CHALLENGE_MODE_END,2649,1,12",
            missing("CHALLENGE_MODE_END", 4),
        ),
        (
            r#"10/7/2026 19:03:02.2242  SPELL_DAMAGE,Player-4101-ACCA502A,"Ulvara-Emberfall-EU",0x514,0x80000000,Vehicle-0-3892-3004-1387-257758-00004679D4,"Ula'tek",0x10a48,0x80000000,8092,"Mind Blast",0x20,Vehicle-0-3892-3004-1387-257758-00004679D4,0000000000000000,1268044623,1268079760,0,0,1470,0,0,0,3,0,100,0,1599.81,-1.23,2610,3.1461,93"#,
            missing("SPELL_DAMAGE", 31),
        ),
    ] {
        assert_eq!(parse(line).unwrap_err(), expected, "{line}");
    }
}

fn combatant_line(stats: &str, tail: &str) -> String {
    format!("10/8/2026 20:41:00.0000  COMBATANT_INFO,Player-1-0A,0,{stats},577,{tail}")
}

const STATS: &str = "11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32";

#[test]
fn combatant_info_reads_every_stat_field() {
    let line = combatant_line(STATS, "[],(0,0,0,0),[]");
    let info = combatant_info(&line);
    assert_eq!(info.spec_id, 577);
    assert_eq!(
        info.stats,
        Some(CombatantStats {
            strength: 11,
            agility: 12,
            stamina: 13,
            intellect: 14,
            after_intellect: [15, 16, 17, 18],
            crit: [19, 20, 21],
            speed: 22,
            leech: 23,
            haste: [24, 25, 26],
            avoidance: 27,
            mastery: 28,
            versatility: [29, 30, 31],
            armor: 32,
        })
    );
}

#[test]
fn combatant_info_reads_gear_with_enchants_and_gem_pairs() {
    let gear =
        "[(1001,300,(7001,7002,0),(10,11),(2001,290,2002,291)),(0,0,(),(),()),(1003,310,(),(),())]";
    let line = combatant_line(STATS, &format!("[],(0,0,0,0),{gear}"));
    let info = combatant_info(&line);
    let slots: Vec<GearSlot> = info.gear().collect();
    assert_eq!(slots.len(), 2);
    assert_eq!(
        (slots[0].position, slots[0].item_id, slots[0].item_level),
        (0, 1001, 300)
    );
    assert_eq!(slots[0].enchants, [7001, 7002, 0]);
    assert_eq!(slots[0].bonus_ids, "10,11");
    assert_eq!(
        slots[0].gems().collect::<Vec<_>>(),
        [(2001, 290), (2002, 291)]
    );
    assert_eq!((slots[1].position, slots[1].item_id), (2, 1003));
    assert_eq!(slots[1].enchants, [0, 0, 0]);
    assert_eq!(slots[1].gems().count(), 0);
}

#[test]
fn combatant_info_keeps_the_talent_entry() {
    let line = combatant_line(STATS, "[(100,200,1),(101,203,2)],(0,0,0,0),[]");
    let info = combatant_info(&line);
    assert_eq!(
        info.talent_picks().collect::<Vec<_>>(),
        [
            TalentPick {
                node: 100,
                entry: 200,
                rank: 1
            },
            TalentPick {
                node: 101,
                entry: 203,
                rank: 2
            },
        ]
    );
    assert_eq!(info.talents().collect::<Vec<_>>(), [(100, 1), (101, 2)]);
}

#[test]
fn a_combatant_info_line_through_its_gear_reads_the_same_info() {
    let through_gear = combatant_line(STATS, "[(100,200,1)],(0,0,0,0),[(1001,300,(7001),(),())]");
    let line = format!("{through_gear},[Player-1-0B,1126,1],57,0,0,0");

    assert_eq!(combatant_info_through_gear(&line), through_gear);
    assert_eq!(combatant_info(&through_gear), combatant_info(&line));
}

#[test]
fn combatant_info_without_stats_still_reads_spec_and_talents() {
    let line = "10/8/2026 20:41:00.0000  COMBATANT_INFO,Player-1-0A,0,nil,nil,nil,nil,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,577,[(100,200,1)]";
    let info = combatant_info(line);
    assert_eq!(info.stats, None);
    assert_eq!(info.spec_id, 577);
    assert_eq!(info.talents().collect::<Vec<_>>(), [(100, 1)]);
    assert_eq!(info.gear().count(), 0);
}
