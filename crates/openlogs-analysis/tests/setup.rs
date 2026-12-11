use openlogs_analysis::{ActorId, Fight, GearItem, load_fight, note_roster_setups};
use openlogs_index::{FightSummary, index_bytes};
use openlogs_parser::Timestamp;

const FAELAN: &str = "Player-4101-8E8C0182";
const MYTHIC_PLUS: &str = include_str!("../../openlogs-index/tests/fixtures/mythic_plus.txt");
const FIXTURE_GEAR: &str = "[(249976,330,(),(7364,0),())]";
const KEY_START: &str = "10/8/2026 20:00:00.0000";
const FIRST_BOSS: &str = "10/8/2026 20:01:00.0000";
const SECOND_BOSS: &str = "10/8/2026 20:04:00.0000";
const TRASH_AFTER_FIRST_BOSS: &str = "10/8/2026 20:03:00.0000";

/// The fixture with Faelan's gear replaced in each `COMBATANT_INFO` line logged at the given time.
fn with_gear(changes: &[(&str, &str)]) -> String {
    MYTHIC_PLUS
        .lines()
        .map(|line| {
            let changed = changes
                .iter()
                .find(|(at, _)| line.starts_with(&format!("{at}  COMBATANT_INFO,{FAELAN},")));
            match changed {
                Some((_, gear)) => line.replace(FIXTURE_GEAR, gear),
                None => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn ts(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}

fn loaded(log: &str, pick: impl Fn(&FightSummary) -> bool) -> (Fight, ActorId) {
    let index = index_bytes(log.as_bytes());
    let summary = index.fights.iter().find(|f| pick(f)).expect("fight exists");
    let mut fight = load_fight(log.as_bytes(), summary);
    note_roster_setups(&mut fight, summary, &index);
    let id = fight.actors.id(FAELAN).expect("Faelan is in the fight");
    (fight, id)
}

fn plain_item(item_id: u32, enchants: [u32; 3]) -> GearItem {
    GearItem {
        position: 0,
        item_id,
        item_level: 300,
        enchants,
        gems: Vec::new(),
    }
}

#[test]
fn boss_pull_setup_is_its_own_snapshot() {
    let log = with_gear(&[(SECOND_BOSS, "[(1001,300,(0,7001),(),())]")]);
    let (fight, id) = loaded(&log, |f| f.start == ts(SECOND_BOSS) && !f.is_combat());
    let setup = &fight.setups[&id];
    assert_eq!(setup.logged_ms, 0);
    assert_eq!(setup.gear, [plain_item(1001, [0, 7001, 0])]);
}

#[test]
fn run_setup_is_the_key_start_snapshot() {
    let log = with_gear(&[
        (KEY_START, "[(1001,300,(),(),())]"),
        (SECOND_BOSS, "[(1002,300,(),(),())]"),
    ]);
    let (run, run_id) = loaded(&log, FightSummary::is_run);
    let (boss, boss_id) = loaded(&log, |f| f.start == ts(SECOND_BOSS) && !f.is_combat());
    assert_eq!(run.setups[&run_id].gear, [plain_item(1001, [0, 0, 0])]);
    assert_eq!(boss.setups[&boss_id].gear, [plain_item(1002, [0, 0, 0])]);
}

#[test]
fn combat_pull_setup_comes_from_the_index() {
    let log = with_gear(&[(FIRST_BOSS, "[(1003,300,(),(),())]")]);
    let (fight, id) = loaded(&log, |f| {
        f.is_combat() && f.start == ts(TRASH_AFTER_FIRST_BOSS)
    });
    let setup = &fight.setups[&id];
    assert!(setup.logged_ms < 0);
    assert_eq!(setup.logged_at, ts(FIRST_BOSS));
    assert_eq!(setup.gear, [plain_item(1003, [0, 0, 0])]);
}
