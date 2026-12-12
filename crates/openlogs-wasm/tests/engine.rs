use openlogs_gamedata::DungeonTable;
use openlogs_parser::Timestamp;
use openlogs_wasm::{DataGame, Engine};
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("../../openlogs-index/tests/fixtures/mini_raid.txt");
/// A synthetic +12 in the real line format.
const MYTHIC_PLUS: &str = include_str!("../../openlogs-index/tests/fixtures/mythic_plus.txt");
const FAELAN: &str = "Faelan";
/// In pull 1 only.
const PYRRIN: &str = "Pyrrin";

fn whole_pull() -> Value {
    json!({ "startMs": null, "endMs": null, "attribution": "augmented", "includeOverkill": false })
}

fn open(log: &str) -> (Engine, Value) {
    open_with(Engine::default(), log)
}

/// The view's runs and boss pulls, without combat pulls.
fn runs_and_boss_pulls(view: &Value) -> Vec<&Value> {
    view["fights"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["combat"].is_null())
        .collect()
}

fn open_with(mut engine: Engine, log: &str) -> (Engine, Value) {
    engine.begin_index();
    for chunk in log.as_bytes().chunks(4096) {
        engine.index_feed(chunk);
    }
    let view = engine.finish_index("log-1", "WoWCombatLog-100726_185823.txt", log.len() as u64);
    (engine, serde_json::from_str(&view).unwrap())
}

fn load(engine: &mut Engine, log: &str, fight: u32) {
    let (part, start) = part_of(engine, log, fight);
    engine.load_fight(part, start, fight).unwrap();
}

fn part_of<'a>(engine: &Engine, log: &'a str, fight: u32) -> (&'a [u8], u64) {
    let (start, end) = engine.fight_range(fight).unwrap();
    (
        &log.as_bytes()[start as usize..(end as usize).min(log.len())],
        start,
    )
}

fn feed_set(engine: &mut Engine, log: &str, fights: &[u32], commands: Value) -> Vec<Value> {
    engine
        .set_begin(fights.to_vec(), &commands.to_string())
        .unwrap();
    for &fight in fights {
        let (part, start) = part_of(engine, log, fight);
        engine.set_feed(part, start, fight).unwrap();
    }
    serde_json::from_str(&engine.set_finish().unwrap()).unwrap()
}

fn call(engine: &Engine, command: &str, args: Value) -> Value {
    serde_json::from_str(&engine.call(command, &args.to_string()).unwrap()).unwrap()
}

fn call_err(engine: &Engine, command: &str, args: Value) -> String {
    engine.call(command, &args.to_string()).unwrap_err()
}

fn assert_camel_case_keys(value: &Value, at: &str) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                assert!(!key.contains('_'), "{at}.{key}");
                assert_camel_case_keys(child, &format!("{at}.{key}"));
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_camel_case_keys(item, at);
            }
        }
        _ => {}
    }
}

#[test]
fn opening_a_log_lists_its_pulls_and_a_stored_index_reopens_it() {
    let (engine, view) = open(FIXTURE);
    assert_eq!(view["cacheHit"], false);
    assert_eq!(view["game"], json!({ "kind": "retail" }));
    let first = &view["fights"][0];
    assert_eq!(
        (
            &first["index"],
            &first["name"],
            &first["outcome"],
            &first["difficultyLabel"],
            &first["playerCount"],
            &first["durationMs"],
        ),
        (
            &json!(1),
            &json!("Ula'tek"),
            &json!("wipe"),
            &json!("Heroic"),
            &json!(2),
            &json!(60_000)
        )
    );
    let start = Timestamp::parse("10/7/2026 19:03:02.0762").unwrap();
    assert_eq!(first["startUnixMs"], start.0 / 1000);
    assert_eq!(view["fights"][2]["outcome"], "incomplete");

    let mut reopened = Engine::default();
    let restored: Value = serde_json::from_str(
        &reopened
            .restore_index(
                &engine.index_json(),
                "log-1",
                "WoWCombatLog-100726_185823.txt",
                1,
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(restored["cacheHit"], true);
    assert_eq!(restored["fights"], view["fights"]);
    load(&mut reopened, FIXTURE, 1);
    assert_eq!(
        call(
            &reopened,
            "damage_done_report",
            json!({ "fightIndex": 1, "filter": whole_pull() })
        )["total"],
        367_019_940
    );
}

#[test]
fn a_grown_log_lists_settled_pulls_and_keeps_the_complete_ones_loaded() {
    let pull_2_start = FIXTURE.find("19:10:00.0000").unwrap();
    let cut = pull_2_start + FIXTURE[pull_2_start..].find('\n').unwrap() + 1;
    let (head, rest) = FIXTURE.split_at(cut);
    let (mut engine, first) = open(head);
    assert_eq!(first["fights"][1]["outcome"], "incomplete");
    load(&mut engine, head, 1);

    engine.index_feed(rest.as_bytes());
    let refreshed: Value = serde_json::from_str(&engine.refresh_index(
        "log-1",
        "WoWCombatLog-100726_185823.txt",
        FIXTURE.len() as u64,
        false,
    ))
    .unwrap();
    let (reference, whole) = open(FIXTURE);
    let listed = refreshed["fights"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1]["outcome"], "wipe");
    for (grown, complete) in listed.iter().zip(whole["fights"].as_array().unwrap()) {
        assert_eq!(grown, complete);
    }
    assert!(engine.touch_fight(1));
    assert_eq!(
        serde_json::from_str::<Value>(&engine.snapshot_json()).unwrap(),
        serde_json::from_str::<Value>(&reference.index_json()).unwrap()
    );
}

#[test]
fn unusable_input_fails_with_a_message() {
    let (_, view) = open("shopping list\nmilk, eggs\n");
    assert_eq!(view["fights"], json!([]));
    assert!(view["warnings"].as_array().unwrap().iter().any(|w| {
        w.as_str()
            .unwrap()
            .contains("does not look like a WoW combat log")
    }));

    let (mut engine, _) = open(FIXTURE);
    assert_eq!(
        engine.fight_range(9).unwrap_err(),
        "Pull 9 does not exist in this log."
    );
    assert_eq!(
        call_err(
            &engine,
            "quick_overview",
            json!({ "fightIndex": 1, "filter": null })
        ),
        "Pull 1 is not loaded."
    );
    load(&mut engine, FIXTURE, 1);
    assert_eq!(
        call_err(
            &engine,
            "compare_pulls",
            json!({ "fightA": 1, "fightB": 9, "attribution": "augmented", "includeOverkill": false })
        ),
        "Pull 9 does not exist in this log."
    );
    let not_a_player =
        json!({ "fightIndex": 1, "player": 0, "metric": "damage", "filter": whole_pull() });
    assert_eq!(
        call_err(&engine, "player_detail", not_a_player),
        "Actor 0 is not a player of this pull"
    );
    let nobody = json!({ "fightIndex": 1, "name": "Nobody", "filter": whole_pull() });
    assert_eq!(
        call_err(&engine, "target_detail", nobody),
        "No enemy named Nobody in this pull"
    );
}

#[test]
fn every_report_reaches_the_ui_with_camel_case_keys() {
    let (mut engine, _) = open(FIXTURE);
    load(&mut engine, FIXTURE, 1);
    load(&mut engine, FIXTURE, 3);
    let pull = |extra: Value| {
        let mut args = json!({ "fightIndex": 1, "filter": whole_pull() });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    };

    let damage = call(&engine, "damage_done_report", pull(json!({})));
    assert_eq!(
        damage["total"], 367_019_940,
        "Faelan's two Arcane Barrages without the killing blow's 10M overkill"
    );
    let with_overkill = json!({ "startMs": null, "endMs": null, "attribution": "augmented", "includeOverkill": true });
    assert_eq!(
        call(
            &engine,
            "damage_done_report",
            pull(json!({ "filter": with_overkill }))
        )["total"],
        377_019_940
    );
    let faelan = damage["players"][0]["player"].clone();
    let reattributed = json!({ "startMs": null, "endMs": null, "attribution": "reattributed", "includeOverkill": false });
    let player = call(
        &engine,
        "player_detail",
        pull(json!({ "player": faelan, "metric": "damage", "filter": reattributed })),
    );
    assert_eq!(player["attribution"], "reattributed");
    let top_target = call(&engine, "target_detail", pull(json!({ "name": "" })));
    assert_eq!(
        top_target["name"], top_target["enemies"][0]["name"],
        "an empty name opens the most damaged enemy"
    );

    let scope = json!({ "perspective": "friendly", "source": [], "target": [], "ability": [] });
    let breakdown = call(
        &engine,
        "breakdown_report",
        pull(json!({ "scope": scope, "metric": "damageDone", "group": "source" })),
    );
    assert_eq!(breakdown["group"], "source");
    assert!(!breakdown["rows"].as_array().unwrap().is_empty());
    let options = call(
        &engine,
        "filter_options",
        pull(json!({ "scope": scope, "metric": "damageDone", "dimension": "ability" })),
    );
    let abilities = options.as_array().unwrap();
    assert!(!abilities.is_empty());
    assert!(abilities.iter().all(|o| o["value"]["kind"] == "ability"));

    let events = call(
        &engine,
        "events",
        pull(json!({
            "scope": scope,
            "metric": "damageDone",
            "options": { "beginCasts": true },
            "page": { "kind": "from", "offset": 0, "limit": 60 }
        })),
    );
    assert_eq!(events["total"], 2, "Faelan's two Arcane Barrages");
    assert_eq!(events["rows"][0]["event"], "SPELL_DAMAGE");
    let timeline = call(
        &engine,
        "timeline",
        pull(json!({
            "scope": scope,
            "metric": "casts",
            "lanes": "source",
            "window": { "startMs": 0, "endMs": 20000 }
        })),
    );
    assert_eq!(timeline["axis"], "source");
    let player_overview = call(
        &engine,
        "player_overview",
        pull(json!({ "player": faelan })),
    );
    assert_eq!(player_overview["setup"]["kind"], "logged");
    let setup_table = call(&engine, "setup_table", json!({ "fightIndex": 1 }));
    let faelan_row = setup_table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["actorId"] == faelan)
        .unwrap();
    assert_eq!(faelan_row["setup"]["kind"], "logged");
    let reports = [
        ("breakdown", breakdown),
        ("options", options),
        (
            "overview",
            call(
                &engine,
                "quick_overview",
                json!({ "fightIndex": 1, "filter": null }),
            ),
        ),
        ("damage", damage),
        ("healing", call(&engine, "healing_report", pull(json!({})))),
        (
            "taken",
            call(&engine, "damage_taken_report", pull(json!({}))),
        ),
        ("player", player),
        ("player overview", player_overview),
        ("setup table", setup_table),
        (
            "ability",
            call(
                &engine,
                "ability_detail",
                pull(json!({ "player": faelan, "spell": 44425, "pet": null, "metric": "damage" })),
            ),
        ),
        ("target", top_target),
        ("deaths", call(&engine, "deaths_report", pull(json!({})))),
        (
            "kills",
            call(
                &engine,
                "deaths_report",
                pull(json!({ "scope": { "perspective": "enemy" } })),
            ),
        ),
        (
            "casts",
            call(
                &engine,
                "casts_report",
                pull(json!({ "scope": scope, "group": "source", "hideProcs": true })),
            ),
        ),
        (
            "auras",
            call(
                &engine,
                "auras_report",
                pull(
                    json!({ "scope": { "perspective": "enemy" }, "kind": "debuffs", "group": "ability" }),
                ),
            ),
        ),
        (
            "interrupts",
            call(
                &engine,
                "interrupts_report",
                pull(json!({ "scope": scope, "group": "source" })),
            ),
        ),
        (
            "resources",
            call(&engine, "resources_report", pull(json!({}))),
        ),
        (
            "comparison",
            call(
                &engine,
                "compare_pulls",
                json!({ "fightA": 1, "fightB": 3, "attribution": "augmented", "includeOverkill": false }),
            ),
        ),
        ("replay", call(&engine, "replay", pull(json!({})))),
        ("events", events),
        ("timeline", timeline),
    ];
    for (name, json) in reports {
        assert_camel_case_keys(&json, name);
    }

    let set = feed_set(
        &mut engine,
        FIXTURE,
        &[1, 3],
        json!([
            { "command": "quick_overview", "args": { "filter": null } },
            { "command": "damage_done_report", "args": { "filter": whole_pull() } },
            { "command": "healing_report", "args": { "filter": whole_pull() } },
            { "command": "damage_taken_report", "args": { "filter": whole_pull() } },
            { "command": "breakdown_report", "args": { "filter": whole_pull(), "scope": scope, "metric": "damageDone", "group": "source" } },
            { "command": "filter_options", "args": { "filter": whole_pull(), "metric": "damageDone", "dimension": "ability" } },
            { "command": "deaths_report", "args": { "filter": whole_pull() } },
            { "command": "casts_report", "args": { "filter": whole_pull(), "scope": scope, "group": "source", "hideProcs": true } },
            { "command": "auras_report", "args": { "filter": whole_pull(), "scope": { "perspective": "enemy" }, "kind": "debuffs", "group": "ability" } },
            { "command": "interrupts_report", "args": { "filter": whole_pull(), "scope": scope, "group": "source" } },
        ]),
    );
    assert_eq!(set.len(), 10);
    assert_eq!(set[0]["pulls"].as_array().unwrap().len(), 2);
    assert_camel_case_keys(&Value::Array(set), "set");
}

fn single_pull_damage(fight: u32) -> Value {
    let (mut engine, _) = open(FIXTURE);
    load(&mut engine, FIXTURE, fight);
    call(
        &engine,
        "damage_done_report",
        json!({ "fightIndex": fight, "filter": whole_pull() }),
    )
}

fn total_of(report: &Value, name: &str) -> u64 {
    let id = actor_id_of(report, name);
    report["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["player"] == id)
        .map_or(0, |p| p["total"].as_u64().unwrap())
}

fn actor_id_of(report: &Value, name: &str) -> Value {
    report["roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .map(|p| p["actorId"].clone())
        .unwrap()
}

fn set_damage() -> Value {
    json!([{ "command": "damage_done_report", "args": { "filter": whole_pull() } }])
}

#[test]
fn a_set_pass_sums_damage_over_its_pulls() {
    let (mut engine, _) = open(FIXTURE);
    let set = feed_set(&mut engine, FIXTURE, &[1, 3], set_damage()).remove(0);
    let (first, third) = (single_pull_damage(1), single_pull_damage(3));
    let sum = |key: &str| first[key].as_u64().unwrap() + third[key].as_u64().unwrap();
    assert_eq!(set["durationMs"].as_u64().unwrap(), sum("durationMs"));
    assert_eq!(set["total"].as_u64().unwrap(), sum("total"));
    assert_eq!(
        total_of(&set, FAELAN),
        total_of(&first, FAELAN) + total_of(&third, FAELAN)
    );
    assert!(
        total_of(&third, FAELAN) > 0,
        "Faelan hits Ula'tek in pull 3"
    );
}

#[test]
fn a_set_pass_lists_deaths_per_pull() {
    let (mut engine, _) = open(FIXTURE);
    let commands = json!([{ "command": "deaths_report", "args": { "filter": whole_pull() } }]);
    let set = feed_set(&mut engine, FIXTURE, &[1, 3], commands).remove(0);
    let pulls = set["pulls"].as_array().unwrap();
    assert_eq!(pulls.len(), 2);
    for (pull, fight) in pulls.iter().zip([1, 3]) {
        let (mut single, _) = open(FIXTURE);
        load(&mut single, FIXTURE, fight);
        let report = call(
            &single,
            "deaths_report",
            json!({ "fightIndex": fight, "filter": whole_pull() }),
        );
        assert_eq!(pull["deaths"], report["deaths"]);
    }
}

#[test]
fn a_player_filter_means_the_same_player_in_every_pull_of_the_set() {
    let (mut engine, _) = open(FIXTURE);
    let set = feed_set(&mut engine, FIXTURE, &[1, 3], set_damage()).remove(0);
    let faelan = actor_id_of(&set, FAELAN);
    let (first, third) = (single_pull_damage(1), single_pull_damage(3));
    assert_ne!(
        faelan,
        actor_id_of(&third, FAELAN),
        "pull 3 alone gives Faelan another id"
    );

    let only_faelan = json!({
        "perspective": "friendly",
        "source": [{ "kind": "player", "actorId": faelan }],
        "target": [],
        "ability": []
    });
    let breakdown = feed_set(
        &mut engine,
        FIXTURE,
        &[1, 3],
        json!([{
            "command": "breakdown_report",
            "args": { "filter": whole_pull(), "scope": only_faelan, "metric": "damageDone", "group": "ability" }
        }]),
    )
    .remove(0);
    assert_eq!(
        breakdown["total"].as_u64().unwrap(),
        total_of(&first, FAELAN) + total_of(&third, FAELAN)
    );
}

#[test]
fn set_pulls_must_come_in_order() {
    let (mut engine, _) = open(FIXTURE);
    engine
        .set_begin(vec![1, 3], &set_damage().to_string())
        .unwrap();
    let (part, start) = part_of(&engine, FIXTURE, 3);
    assert_eq!(
        engine.set_feed(part, start, 3).unwrap_err(),
        "Pull 3 is not the next pull of the set."
    );
    let (part, start) = part_of(&engine, FIXTURE, 1);
    engine.set_feed(part, start, 1).unwrap();
    assert_eq!(
        engine.set_finish().unwrap_err(),
        "The pull set is incomplete."
    );
    assert!(
        engine
            .set_begin(vec![1, 9], &set_damage().to_string())
            .is_err()
    );
    assert_eq!(
        engine.set_finish().unwrap_err(),
        "No pull set is being read.",
        "a failed begin ends the earlier pass"
    );
}

#[test]
fn a_set_pass_unloads_the_pulls_loaded_before() {
    let (mut engine, _) = open(FIXTURE);
    load(&mut engine, FIXTURE, 1);
    feed_set(&mut engine, FIXTURE, &[1, 3], set_damage());
    assert!(!engine.touch_fight(1));
}

#[test]
fn a_player_filter_counts_only_the_pulls_the_player_was_in() {
    let overheal = "8526,8526,8526,0,nil";
    assert!(FIXTURE.contains(overheal));
    let log = FIXTURE.replacen(overheal, "8526,8526,0,0,nil", 1);
    let (mut engine, _) = open(&log);
    let healing = json!([{ "command": "healing_report", "args": { "filter": whole_pull() } }]);
    let set = feed_set(&mut engine, &log, &[1, 3], healing).remove(0);
    let pyrrin_healing = |pyrrin: Value| {
        json!({
            "filter": whole_pull(),
            "scope": {
                "perspective": "friendly",
                "source": [{ "kind": "player", "actorId": pyrrin }],
                "target": [],
                "ability": []
            },
            "metric": "healing",
            "group": "ability"
        })
    };
    let scoped = feed_set(
        &mut engine,
        &log,
        &[1, 3],
        json!([{ "command": "breakdown_report", "args": pyrrin_healing(actor_id_of(&set, PYRRIN)) }]),
    )
    .remove(0);

    load(&mut engine, &log, 1);
    let healing_1 = call(
        &engine,
        "healing_report",
        json!({ "fightIndex": 1, "filter": whole_pull() }),
    );
    let mut args = pyrrin_healing(actor_id_of(&healing_1, PYRRIN));
    args["fightIndex"] = json!(1);
    let first = call(&engine, "breakdown_report", args);
    assert_eq!(first["total"], 8_526);
    assert_eq!(scoped["total"], first["total"]);
}

#[test]
fn a_range_overview_keeps_the_whole_pull_markers_and_names_their_players() {
    // Without COMBATANT_INFO Faelan has no spec, so only his death marker can add him.
    let log: String = FIXTURE
        .lines()
        .filter(|line| !line.contains("COMBATANT_INFO,Player-4101-8E8C0182"))
        .map(|line| format!("{line}\n"))
        .collect();
    let (mut engine, _) = open(&log);
    load(&mut engine, &log, 1);
    let first_second = json!({ "startMs": 0, "endMs": 1000, "attribution": "augmented", "includeOverkill": false });
    let overview = call(
        &engine,
        "quick_overview",
        json!({ "fightIndex": 1, "filter": first_second }),
    );
    assert_eq!(overview["kpis"]["durationMs"], 1_000);
    assert_eq!(
        overview["timeline"]["durationMs"], 60_000,
        "the axis keeps the pull length"
    );
    assert_eq!(overview["deaths"], json!([]), "Faelan dies after the range");
    let markers = overview["timeline"]["markers"]["deaths"]
        .as_array()
        .unwrap();
    assert_eq!(markers.len(), 1);
    assert!(
        overview["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["actorId"] == markers[0]["player"] && p["name"] == FAELAN)
    );
}

#[test]
fn comparing_pulls_lists_every_player_of_either_pull_while_both_stay_loaded() {
    let (mut engine, _) = open(FIXTURE);
    load(&mut engine, FIXTURE, 1);
    load(&mut engine, FIXTURE, 3);
    let compare =
        json!({ "fightA": 1, "fightB": 3, "attribution": "augmented", "includeOverkill": false });
    let comparison = call(&engine, "compare_pulls", compare.clone());
    assert_eq!(
        (
            &comparison["a"]["fightIndex"],
            &comparison["b"]["fightIndex"]
        ),
        (&json!(1), &json!(3))
    );
    assert_eq!(
        comparison["a"]["overview"]["deaths"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "Faelan dies in the first pull"
    );

    let row = |name: &str| {
        comparison["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["player"]["name"] == name)
            .unwrap()
            .clone()
    };
    let faelan = row(FAELAN);
    assert!((faelan["a"]["dps"].as_f64().unwrap() - 367_019_940.0 / 60.0).abs() < 1e-6);
    assert_eq!(faelan["a"]["deaths"], 1);
    assert!(
        faelan["b"]["dps"].as_f64().unwrap() > 0.0,
        "Faelan hits Ula'tek in pull 3"
    );
    let pyrrin = row(PYRRIN);
    assert!(pyrrin["a"].is_object() && pyrrin["b"].is_null() && pyrrin["dpsDelta"].is_null());

    assert!(engine.touch_fight(1));
    load(&mut engine, FIXTURE, 2);
    assert_eq!(
        call_err(&engine, "compare_pulls", compare),
        "Pull 3 is not loaded.",
        "only the two most recently used pulls stay loaded"
    );
    assert!(!engine.touch_fight(3));
}

#[test]
fn opening_a_mythic_plus_log_lists_the_run_and_its_boss_pulls() {
    let (_, view) = open(MYTHIC_PLUS);
    let rows: Vec<_> = runs_and_boss_pulls(&view)
        .iter()
        .map(|f| {
            (
                f["index"].clone(),
                f["name"].clone(),
                f["outcome"].clone(),
                f["runIndex"].clone(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                json!(1),
                json!("Priory of the Sacred Flame"),
                json!("kill"),
                Value::Null
            ),
            (json!(3), json!("Captain Dailcry"), json!("kill"), json!(1)),
            (json!(5), json!("Baron Braunpyke"), json!("wipe"), json!(1)),
            (json!(6), json!("Baron Braunpyke"), json!("kill"), json!(1)),
        ]
    );
    let run = &view["fights"][0];
    assert_eq!(
        run["run"],
        json!({
            "key": {
                "challengeModeId": 499,
                "keystoneLevel": 12,
                "affixIds": [10, 147, 9],
                "totalTimeMs": 600_000,
                "bosses": null,
                "timer": null,
            },
            "instanceId": 2649,
            "killedBosses": 2,
            "running": false,
            "provisional": false,
        })
    );
    assert_eq!(
        (
            &run["durationMs"],
            &run["playerCount"],
            &run["bossHpPercent"]
        ),
        (&json!(600_000), &json!(2), &Value::Null)
    );
    assert_eq!(view["fights"][1]["run"], Value::Null);
    assert_eq!(view["fights"][1]["difficultyLabel"], "Mythic+");
    assert_eq!(view["zone"], "Priory of the Sacred Flame");
}

/// A Blackrock Depths visit: a trash pack, then High Interrogator Gerstahn killed.
const DUNGEON_VISIT: &str = "11/17/2026 20:00:00.0000  ZONE_CHANGE,230,\"Blackrock Depths\",1
11/17/2026 20:00:10.0000  SPELL_DAMAGE,Player-6949-0066C9DA,\"Ravel-Ashwood-Normal-EU\",0x511,0x80000000,Creature-0-5250-230-110435-8901-000016ABCD,\"Anvilrage Guardsman\",0xa48,0x80000000,44425,\"Arcane Barrage\",0x40,Creature-0-5250-230-110435-8901-000016ABCD,0000000000000000,1000,50000000,0,0,0,0,0,0,1,0,0,0,1590.00,-3.00,2308,1.0000,80,100,100,-1,64,0,0,0,nil,nil,nil,ST
11/17/2026 20:00:12.0000  UNIT_DIED,0000000000000000,nil,0x80000000,0x80000000,Creature-0-5250-230-110435-8901-000016ABCD,\"Anvilrage Guardsman\",0xa48,0x80000000,0
11/17/2026 20:00:30.0000  ENCOUNTER_START,227,\"High Interrogator Gerstahn\",1,5,230
11/17/2026 20:00:40.0000  ENCOUNTER_END,227,\"High Interrogator Gerstahn\",1,5,1,10000
11/17/2026 20:00:45.0000  ZONE_CHANGE,230,\"Blackrock Depths\",1
";

#[test]
fn a_refresh_inside_a_dungeon_marks_the_run_running() {
    let (mut engine, _) = open("");
    engine.index_feed(DUNGEON_VISIT.as_bytes());
    let view: Value = serde_json::from_str(&engine.refresh_index(
        "log-1",
        "WoWCombatLog-111726_200000.txt",
        DUNGEON_VISIT.len() as u64,
        true,
    ))
    .unwrap();
    let run = &view["fights"][0];
    assert_eq!(
        (&run["outcome"], &run["run"]),
        (
            &json!("incomplete"),
            &json!({ "key": null, "instanceId": 230, "killedBosses": 1, "running": true, "provisional": true })
        )
    );
}

/// Priory: three bosses, 1950/1560/1170 s.
fn with_dungeons() -> Engine {
    let table = DungeonTable::from_csv(
        include_bytes!("../../openlogs-gamedata/tests/fixtures/MapChallengeMode.csv"),
        include_bytes!("../../openlogs-gamedata/tests/fixtures/DungeonEncounter.csv"),
    )
    .unwrap();
    let mut engine = Engine::default();
    engine.set_dungeons(&table.to_json()).unwrap();
    engine
}

/// `MYTHIC_PLUS` with Prioress Murrpray killed before the run's end, which logs `total_ms`.
fn every_boss_killed(total_ms: u64) -> String {
    MYTHIC_PLUS
        .lines()
        .flat_map(|line| {
            if line.contains("CHALLENGE_MODE_END") {
                vec![
                    "10/8/2026 20:09:00.0000  ENCOUNTER_START,2848,\"Prioress Murrpray\",8,5,2649"
                        .to_string(),
                    "10/8/2026 20:09:50.0000  ENCOUNTER_END,2848,\"Prioress Murrpray\",8,5,1,50000"
                        .to_string(),
                    format!("10/8/2026 20:10:00.0000  CHALLENGE_MODE_END,2649,1,12,{total_ms}"),
                ]
            } else {
                vec![line.to_string()]
            }
        })
        .map(|line| line + "\n")
        .collect()
}

#[test]
fn dungeon_data_decides_the_result_of_a_run() {
    let (_, view) = open_with(with_dungeons(), MYTHIC_PLUS);
    let run = &view["fights"][0];
    assert_eq!(run["outcome"], "wipe", "Prioress Murrpray lives");
    assert_eq!(
        run["run"]["key"]["bosses"],
        json!({ "killed": 2, "total": 3 })
    );
    assert_eq!(run["run"]["key"]["timer"], Value::Null);
    let outcomes: Vec<_> = runs_and_boss_pulls(&view)[1..]
        .iter()
        .map(|f| f["outcome"].clone())
        .collect();
    assert_eq!(
        outcomes,
        [json!("kill"), json!("wipe"), json!("kill")],
        "boss pulls keep their outcome"
    );

    for (total_ms, timer) in [
        (600_000, json!({ "kind": "inTime", "upgrades": 3 })),
        (2_000_000, json!({ "kind": "overTime" })),
    ] {
        let (_, view) = open_with(with_dungeons(), &every_boss_killed(total_ms));
        assert_eq!(view["fights"][0]["outcome"], "kill");
        assert_eq!(
            view["fights"][0]["run"]["key"]["bosses"],
            json!({ "killed": 3, "total": 3 })
        );
        assert_eq!(
            view["fights"][0]["run"]["key"]["timer"], timer,
            "{total_ms} ms"
        );
    }
}

#[test]
fn a_run_opens_like_a_pull_with_boss_phases_and_no_boss_hp() {
    let (mut engine, _) = open(MYTHIC_PLUS);
    load(&mut engine, MYTHIC_PLUS, 1);
    let run = call(
        &engine,
        "quick_overview",
        json!({ "fightIndex": 1, "filter": null }),
    );
    let kpis = &run["kpis"];
    assert_eq!(
        (&kpis["players"], &kpis["durationMs"], &kpis["deaths"]),
        (&json!(2), &json!(600_000), &json!(1))
    );
    assert!(
        run["timeline"]["bossHp"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_null)
    );
    assert_eq!(run["timeline"]["markers"]["bossCasts"], json!([]));
    let phases = run["timeline"]["phases"].as_array().unwrap();
    assert_eq!(phases.len(), 7);
    assert_eq!(
        phases[0],
        json!({ "kind": "trash", "number": 1, "startMs": 0, "endMs": 60_000, "name": null })
    );
    assert_eq!(
        (&phases[1]["kind"], &phases[1]["name"]),
        (&json!("boss"), &json!("Captain Dailcry"))
    );

    let damage = |filter: Value| {
        call(
            &engine,
            "damage_done_report",
            json!({ "fightIndex": 1, "filter": filter }),
        )["total"]
            .clone()
    };
    assert_eq!(
        damage(whole_pull()),
        610_000_000,
        "trash and boss damage of the whole run"
    );
    let second_baron = json!({ "startMs": 360000, "endMs": 420000, "attribution": "augmented", "includeOverkill": false });
    assert_eq!(damage(second_baron), 400_000_000);

    load(&mut engine, MYTHIC_PLUS, 3);
    let pull = call(
        &engine,
        "quick_overview",
        json!({ "fightIndex": 3, "filter": null }),
    );
    assert!(
        pull["timeline"]["bossHp"]
            .as_array()
            .unwrap()
            .iter()
            .any(|hp| !hp.is_null()),
        "a boss pull of the run keeps its boss HP"
    );
}

/// The class each named player of the open-world log's combat pull takes from their casts.
fn classes_from_casts(engine: Engine, log: &str, [ravel, brakk]: [&str; 2]) -> (Value, Value) {
    let (mut engine, view) = open_with(engine, log);
    let pull = view["fights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| !f["combat"].is_null())
        .unwrap()["index"]
        .as_u64()
        .unwrap() as u32;
    load(&mut engine, log, pull);
    let report = call(
        &engine,
        "damage_done_report",
        json!({ "fightIndex": pull, "filter": whole_pull() }),
    );
    let class_of = |name: &str| {
        report["roster"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()["classId"]
            .clone()
    };
    (class_of(ravel), class_of(brakk))
}

#[test]
fn a_log_reads_the_spell_classes_of_its_own_game() {
    const FOREVER: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    let retail = FOREVER.replacen("PROJECT_ID,18", "PROJECT_ID,1", 1);
    let rogue_and_warrior = r#"{"classSpells":[100,1657],"crowdControl":[],"families":[4,8]}"#;
    let warrior_and_rogue = r#"{"classSpells":[100,1657],"crowdControl":[],"families":[8,4]}"#;
    let engine = |retail_table: &str, forever_table: &str| {
        let mut engine = Engine::default();
        engine
            .set_spell_classes(DataGame::Retail, retail_table)
            .unwrap();
        engine
            .set_spell_classes(DataGame::Forever, forever_table)
            .unwrap();
        engine
    };

    assert_eq!(
        classes_from_casts(
            engine(warrior_and_rogue, rogue_and_warrior),
            FOREVER,
            ["Ravel Ashwood", "Brakk Thornfield"]
        ),
        (json!(4), json!(1))
    );
    assert_eq!(
        classes_from_casts(
            engine(rogue_and_warrior, warrior_and_rogue),
            &retail,
            ["Ravel", "Brakk"]
        ),
        (json!(4), json!(1))
    );
}

#[test]
fn a_forever_player_shows_the_tree_of_their_talents() {
    const OPEN_WORLD: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    let header_end = OPEN_WORLD.find('\n').unwrap() + 1;
    let log = format!(
        "{}11/5/2026 02:45:20.8301  COMBATANT_INFO,Player-6949-0066C9DA,0,118,217,173,35,63,0,0,0,56,56,56,0,0,0,0,0,0,0,0,0,0,1372,1488,[(1,1,5),(1,2,30),(2,1,16)],(0,0,0,0),[],[],0,0,0,0\n{}",
        &OPEN_WORLD[..header_end],
        &OPEN_WORLD[header_end..]
    );
    let mut engine = Engine::default();
    engine
        .set_talent_trees(
            DataGame::Forever,
            r#"{"trees":[{"id":181,"classId":4,"name":"Combat","icon":"ability_backstab"},{"id":182,"classId":4,"name":"Assassination","icon":"ability_rogue_eviscerate"}],"nodes":[[1,181],[2,182]],"specClasses":[[1488,4]]}"#,
        )
        .unwrap();
    let (mut engine, view) = open_with(engine, &log);
    let pull = view["fights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| !f["combat"].is_null())
        .unwrap()["index"]
        .as_u64()
        .unwrap() as u32;
    load(&mut engine, &log, pull);
    let report = call(
        &engine,
        "damage_done_report",
        json!({ "fightIndex": pull, "filter": whole_pull() }),
    );
    let ravel = report["roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Ravel Ashwood")
        .unwrap();

    assert_eq!(
        (
            &ravel["classId"],
            &ravel["specName"],
            &ravel["specIcon"],
            &ravel["role"]
        ),
        (
            &json!(4),
            &json!("Combat Rogue"),
            &json!("ability_backstab"),
            &json!("damage")
        )
    );
}

#[test]
fn players_without_a_spec_take_the_class_of_their_casts() {
    const OPEN_WORLD: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    let mut engine = Engine::default();
    let charge_and_sinister_strike =
        r#"{"classSpells":[100,1657],"crowdControl":[],"families":[4,8]}"#;
    engine
        .set_spell_classes(DataGame::Forever, charge_and_sinister_strike)
        .unwrap();
    let (mut engine, view) = open_with(engine, OPEN_WORLD);
    let pull = view["fights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| !f["combat"].is_null())
        .unwrap()["index"]
        .as_u64()
        .unwrap() as u32;
    let class_of = |report: &Value, name: &str| {
        report["roster"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()["classId"]
            .clone()
    };

    load(&mut engine, OPEN_WORLD, pull);
    let single = call(
        &engine,
        "damage_done_report",
        json!({ "fightIndex": pull, "filter": whole_pull() }),
    );
    let set = feed_set(&mut engine, OPEN_WORLD, &[pull], set_damage()).remove(0);

    for report in [single, set] {
        assert_eq!(class_of(&report, "Ravel Ashwood"), 4);
        assert_eq!(class_of(&report, "Brakk Thornfield"), 1);
    }
}

#[test]
fn opening_a_forever_open_world_log_lists_its_combat_pull() {
    const OPEN_WORLD: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    let (mut engine, view) = open(OPEN_WORLD);
    let rows: Vec<_> = view["fights"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| !f["combat"].is_null())
        .collect();
    assert_eq!(rows.len(), 1);
    let row = rows[0];
    assert_eq!(row["combat"], json!({ "enemyCount": 1 }));
    assert_eq!(row["outcome"], "kill");
    assert!(row["playerCount"].as_u64().unwrap() >= 1);

    let pull = row["index"].as_u64().unwrap() as u32;
    load(&mut engine, OPEN_WORLD, pull);
    let report = call(
        &engine,
        "damage_done_report",
        json!({ "fightIndex": pull, "filter": whole_pull() }),
    );
    assert!(report["total"].as_u64().unwrap() > 0);
}

#[test]
fn a_log_view_names_the_game_data_its_game_reads() {
    const OPEN_WORLD: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    assert_eq!(open(OPEN_WORLD).1["dataGame"], "forever");
    assert_eq!(open(FIXTURE).1["dataGame"], "retail");
}

#[test]
fn a_forever_log_names_its_players_in_full() {
    const OPEN_WORLD: &str =
        include_str!("../../openlogs-index/tests/fixtures/forever_open_world.txt");
    let (mut engine, view) = open(OPEN_WORLD);
    let pull = view["fights"][0]["index"].as_u64().unwrap() as u32;
    load(&mut engine, OPEN_WORLD, pull);
    let scope = json!({ "perspective": "friendly", "source": [], "target": [], "ability": [] });
    let breakdown = call(
        &engine,
        "breakdown_report",
        json!({ "fightIndex": pull, "filter": whole_pull(), "scope": scope, "metric": "damageDone", "group": "source" }),
    );
    let names: Vec<_> = breakdown["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Ravel Ashwood"), "{names:?}");
}
