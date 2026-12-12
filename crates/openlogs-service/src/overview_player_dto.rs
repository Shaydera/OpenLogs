use std::collections::BTreeMap;

use openlogs_analysis::{
    ActorId, Fight, FightKind, InterruptsReport, PlayerAbilities, PlayerOverview, Setup, SpellId,
};
use openlogs_gamedata::{Curated, PrimaryStat};
use openlogs_index::DataGame;
use openlogs_parser::CombatantStats;
use serde::Serialize;

use crate::interrupts_dto::{DispelDto, InterruptDto, interrupts_report_dto};
use crate::log_dto::unix_ms;
use crate::overview_dto::{PlayerRef, SpellRef, player_ref};
use crate::player_dto::{
    PlayerDeathDto, add_spells, death_dtos, page_roster, spec_name, taken_rows,
};
use crate::report_dto::{AbilityRowDto, Names, TakenSpellDto};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerOverviewDto {
    pub player: PlayerRef,
    pub spec_name: Option<String>,
    pub item_level: Option<u32>,
    pub max_hp: Option<u64>,
    pub setup: SetupStateDto,
    pub damage: SpellBreakdownDto<OverviewAbilityDto>,
    pub healing: SpellBreakdownDto<OverviewAbilityDto>,
    pub taken: SpellBreakdownDto<TakenSpellDto>,
    pub deaths: Vec<PlayerDeathDto>,
    pub interrupts: Vec<InterruptDto>,
    pub dispels: Vec<DispelDto>,
    pub roster: Vec<PlayerRef>,
    pub spells: BTreeMap<SpellId, SpellRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewAbilityDto {
    #[serde(flatten)]
    pub row: AbilityRowDto,
    /// Pet names merged into the pet row; 0 for other rows.
    pub pets: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SetupStateDto {
    /// The game logs no setups the app reads.
    Unsupported,
    Missing,
    Logged(SetupDto),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupDto {
    pub game: DataGame,
    /// Retail: the spec ID; Forever: the class ID; the key into the talent layouts.
    pub layout_key: Option<u32>,
    pub snapshot: SnapshotDto,
    pub stats: Vec<StatDto>,
    pub gear: Vec<GearDto>,
    pub talents: Vec<TalentPickDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SnapshotDto {
    PullStart,
    KeyStart,
    /// Logged before the pull, at the log time `unix_ms` (as `log_dto::unix_ms`).
    Before {
        unix_ms: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatDto {
    pub key: StatKey,
    /// Crit, Haste and Versatility: the three logged values; one value otherwise.
    pub values: Vec<u32>,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatKey {
    Strength,
    Agility,
    Stamina,
    Intellect,
    Crit,
    Haste,
    Mastery,
    Versatility,
    Avoidance,
    Leech,
    Speed,
    Armor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GearDto {
    pub slot: GearSlotDto,
    pub item_id: u32,
    pub item_level: u32,
    /// The permanent, temporary and third enchant as logged; 0 for none.
    pub enchant_ids: [u32; 3],
    pub gems: Vec<GemDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GemDto {
    pub item_id: u32,
    pub item_level: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GearSlotDto {
    Head,
    Neck,
    Shoulder,
    Shirt,
    Chest,
    Waist,
    Legs,
    Feet,
    Wrist,
    Hands,
    Finger1,
    Finger2,
    Trinket1,
    Trinket2,
    Back,
    MainHand,
    OffHand,
    Ranged,
    Tabard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TalentPickDto {
    pub node: u32,
    pub entry: u32,
    pub rank: u32,
}

/// Every row, largest first, summing to `total`; the UI shows the top ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellBreakdownDto<Row> {
    pub total: u64,
    pub rows: Vec<Row>,
}

impl From<PrimaryStat> for StatKey {
    fn from(stat: PrimaryStat) -> Self {
        match stat {
            PrimaryStat::Strength => StatKey::Strength,
            PrimaryStat::Agility => StatKey::Agility,
            PrimaryStat::Intellect => StatKey::Intellect,
        }
    }
}

const PRIMARY_STATS: [StatKey; 3] = [StatKey::Strength, StatKey::Agility, StatKey::Intellect];
const RETAIL_STATS_AFTER_PRIMARY: [StatKey; 9] = [
    StatKey::Stamina,
    StatKey::Crit,
    StatKey::Haste,
    StatKey::Mastery,
    StatKey::Versatility,
    StatKey::Avoidance,
    StatKey::Leech,
    StatKey::Speed,
    StatKey::Armor,
];
const FOREVER_STATS: [StatKey; 6] = [
    StatKey::Strength,
    StatKey::Agility,
    StatKey::Stamina,
    StatKey::Intellect,
    StatKey::Crit,
    StatKey::Armor,
];

const RETAIL_SLOTS: [GearSlotDto; 18] = [
    GearSlotDto::Head,
    GearSlotDto::Neck,
    GearSlotDto::Shoulder,
    GearSlotDto::Shirt,
    GearSlotDto::Chest,
    GearSlotDto::Waist,
    GearSlotDto::Legs,
    GearSlotDto::Feet,
    GearSlotDto::Wrist,
    GearSlotDto::Hands,
    GearSlotDto::Finger1,
    GearSlotDto::Finger2,
    GearSlotDto::Trinket1,
    GearSlotDto::Trinket2,
    GearSlotDto::Back,
    GearSlotDto::MainHand,
    GearSlotDto::OffHand,
    GearSlotDto::Tabard,
];
const FOREVER_SLOTS: [GearSlotDto; 19] = [
    GearSlotDto::Head,
    GearSlotDto::Neck,
    GearSlotDto::Shoulder,
    GearSlotDto::Shirt,
    GearSlotDto::Chest,
    GearSlotDto::Waist,
    GearSlotDto::Legs,
    GearSlotDto::Feet,
    GearSlotDto::Wrist,
    GearSlotDto::Hands,
    GearSlotDto::Finger1,
    GearSlotDto::Finger2,
    GearSlotDto::Trinket1,
    GearSlotDto::Trinket2,
    GearSlotDto::Back,
    GearSlotDto::MainHand,
    GearSlotDto::OffHand,
    GearSlotDto::Ranged,
    GearSlotDto::Tabard,
];

fn stat_values(stats: &CombatantStats, key: StatKey) -> Vec<u32> {
    match key {
        StatKey::Strength => vec![stats.strength],
        StatKey::Agility => vec![stats.agility],
        StatKey::Stamina => vec![stats.stamina],
        StatKey::Intellect => vec![stats.intellect],
        StatKey::Crit => stats.crit.to_vec(),
        StatKey::Haste => stats.haste.to_vec(),
        StatKey::Mastery => vec![stats.mastery],
        StatKey::Versatility => stats.versatility.to_vec(),
        StatKey::Avoidance => vec![stats.avoidance],
        StatKey::Leech => vec![stats.leech],
        StatKey::Speed => vec![stats.speed],
        StatKey::Armor => vec![stats.armor],
    }
}

fn stat_dtos(stats: &CombatantStats, game: DataGame, spec_id: Option<u32>) -> Vec<StatDto> {
    let keys: Vec<(StatKey, bool)> = match game {
        DataGame::Forever => FOREVER_STATS.iter().map(|&key| (key, false)).collect(),
        DataGame::Retail => {
            let leading = match spec_id.and_then(openlogs_gamedata::spec) {
                Some(spec) => vec![(spec.primary_stat.into(), true)],
                None => PRIMARY_STATS.iter().map(|&key| (key, false)).collect(),
            };
            leading
                .into_iter()
                .chain(RETAIL_STATS_AFTER_PRIMARY.iter().map(|&key| (key, false)))
                .collect()
        }
    };
    keys.into_iter()
        .map(|(key, primary)| StatDto {
            key,
            values: stat_values(stats, key),
            primary,
        })
        .collect()
}

fn snapshot(kind: FightKind, setup: &Setup) -> SnapshotDto {
    match kind {
        FightKind::Run => SnapshotDto::KeyStart,
        _ if setup.logged_ms < 0 => SnapshotDto::Before {
            unix_ms: unix_ms(setup.logged_at),
        },
        _ => SnapshotDto::PullStart,
    }
}

fn setup_dto(fight: &Fight, player: ActorId, setup: &Setup, game: DataGame) -> SetupDto {
    let actor = fight.actors.get(player);
    let (layout_key, slots) = match game {
        DataGame::Retail => (actor.spec_id, &RETAIL_SLOTS[..]),
        DataGame::Forever => (actor.class(), &FOREVER_SLOTS[..]),
    };
    SetupDto {
        game,
        layout_key,
        snapshot: snapshot(fight.kind, setup),
        stats: setup
            .stats
            .as_ref()
            .map_or_else(Vec::new, |stats| stat_dtos(stats, game, actor.spec_id)),
        gear: setup
            .gear
            .iter()
            .filter_map(|item| {
                Some(GearDto {
                    slot: *slots.get(usize::from(item.position))?,
                    item_id: item.item_id,
                    item_level: item.item_level,
                    enchant_ids: item.enchants,
                    gems: item
                        .gems
                        .iter()
                        .map(|&(item_id, item_level)| GemDto {
                            item_id,
                            item_level,
                        })
                        .collect(),
                })
            })
            .collect(),
        talents: setup
            .talents
            .iter()
            .map(|pick| TalentPickDto {
                node: pick.node,
                entry: pick.entry,
                rank: pick.rank,
            })
            .collect(),
    }
}

pub(crate) fn setup_state(
    fight: &Fight,
    player: ActorId,
    game: DataGame,
    setup_supported: bool,
) -> SetupStateDto {
    if !setup_supported {
        return SetupStateDto::Unsupported;
    }
    match fight.setups.get(&player) {
        Some(setup) => SetupStateDto::Logged(setup_dto(fight, player, setup, game)),
        None => SetupStateDto::Missing,
    }
}

fn ability_breakdown(
    names: &mut Names,
    metric: &PlayerAbilities,
) -> SpellBreakdownDto<OverviewAbilityDto> {
    SpellBreakdownDto {
        total: metric.total,
        rows: metric
            .abilities
            .iter()
            .map(|ability| OverviewAbilityDto {
                row: names.row(&ability.row),
                pets: ability.pets,
            })
            .collect(),
    }
}

/// `kicks` are the player's own interrupts and dispels, in the overview's filter.
pub fn player_overview_dto(
    fight: &Fight,
    curated: &Curated,
    overview: &PlayerOverview,
    kicks: &InterruptsReport,
    game: DataGame,
    setup_supported: bool,
) -> PlayerOverviewDto {
    let player = overview.player;
    let mut names = Names::new(fight);
    let damage_breakdown = ability_breakdown(&mut names, &overview.damage);
    let healing_breakdown = ability_breakdown(&mut names, &overview.healing);
    let taken = taken_rows(&mut names, &overview.taken_by_spell);
    let mut context_spells = BTreeMap::new();
    let deaths = death_dtos(
        fight,
        curated,
        &mut names,
        &overview.deaths,
        &mut context_spells,
    );
    let kicks = interrupts_report_dto(fight, kicks);
    let (mut referenced, mut spells) = names.finish();
    // Consumables the context names but the log never cast (the curated representative).
    add_spells(&mut spells, context_spells);
    add_spells(&mut spells, kicks.spells);
    referenced.extend(kicks.roster);
    let actor = fight.actors.get(player);
    PlayerOverviewDto {
        player: player_ref(fight, player),
        spec_name: spec_name(fight, player),
        item_level: actor.item_level,
        max_hp: actor.max_hp,
        setup: setup_state(fight, player, game, setup_supported),
        damage: damage_breakdown,
        healing: healing_breakdown,
        taken: SpellBreakdownDto {
            total: taken.iter().map(|row| row.amount).sum(),
            rows: taken,
        },
        deaths,
        interrupts: kicks.interrupts,
        dispels: kicks.dispels,
        roster: page_roster(fight, referenced),
        spells,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupRowDto {
    pub actor_id: ActorId,
    pub item_level: Option<u32>,
    pub class_name: Option<String>,
    pub setup: SetupStateDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupTableDto {
    pub rows: Vec<SetupRowDto>,
}

pub fn setup_table_dto(fight: &Fight, game: DataGame, setup_supported: bool) -> SetupTableDto {
    let rows = fight
        .actors
        .players()
        .map(|actor| SetupRowDto {
            actor_id: actor.id,
            item_level: actor.item_level,
            class_name: actor
                .class()
                .and_then(openlogs_gamedata::class)
                .map(|class| class.name.to_string()),
            setup: setup_state(fight, actor.id, game, setup_supported),
        })
        .collect();
    SetupTableDto { rows }
}

#[cfg(test)]
mod tests {
    use openlogs_analysis::{Actors, Event, EventKind, GearItem, NO_SPELL, NOBODY};
    use openlogs_parser::{TalentPick, Timestamp};

    use super::*;
    use crate::report_dto::{AttributionDto, FilterDto};
    use crate::test_fight::{HOSTILE_FLAGS, PLAYER_FLAGS, damage_event, fight, heal_event, unit};

    const HAVOC: u32 = 577;
    const CHAOS_STRIKE: SpellId = 162794;
    const BLADE_DANCE: SpellId = 188499;
    const DISRUPT: SpellId = 183752;

    fn whole() -> FilterDto {
        FilterDto {
            start_ms: None,
            end_ms: None,
            attribution: AttributionDto::Augmented,
            include_overkill: false,
            death_cutoff: None,
            known_cut_ms: None,
        }
    }

    fn stats() -> CombatantStats {
        CombatantStats {
            strength: 1_200,
            agility: 41_000,
            stamina: 210_000,
            intellect: 1_100,
            after_intellect: [0; 4],
            crit: [10, 11, 12],
            speed: 4,
            leech: 5,
            haste: [20, 21, 22],
            avoidance: 6,
            mastery: 30,
            versatility: [40, 41, 42],
            armor: 9_000,
        }
    }

    fn item(position: u8) -> GearItem {
        GearItem {
            position,
            item_id: 212_000 + u32::from(position),
            item_level: 639,
            enchants: [0; 3],
            gems: Vec::new(),
        }
    }

    fn setup(logged_ms: i32, logged_at: &str, gear: Vec<GearItem>) -> Setup {
        Setup {
            logged_ms,
            logged_at: Timestamp::parse(logged_at).unwrap(),
            stats: Some(stats()),
            gear,
            talents: vec![TalentPick {
                node: 90_912,
                entry: 112_853,
                rank: 1,
            }],
        }
    }

    fn taken(t: i32, boss: ActorId, player: ActorId, spell: SpellId, amount: u64) -> Event {
        Event {
            source_logged_hostile: true,
            target_logged_hostile: false,
            ..damage_event(t, boss, player, spell, amount, NOBODY)
        }
    }

    fn interrupt(source: ActorId, boss: ActorId) -> Event {
        Event {
            t: 5_000,
            source,
            target: boss,
            spell: DISRUPT,
            kind: EventKind::Interrupt {
                interrupted: 1_216_001,
            },
            source_logged_hostile: false,
            target_logged_hostile: true,
            unit_hp: None,
        }
    }

    // A Havoc Demon Hunter who hits the boss for 1000 and 500, heals for 300, takes 700 and
    // kicks once; a priest kicks once too.
    fn raid(kind: FightKind, spec: Option<u32>, setup: Option<Setup>) -> (Fight, ActorId) {
        let mut actors = Actors::new();
        let hunter = unit(
            &mut actors,
            "Player-1",
            "Vaelith-Emberfall-EU",
            PLAYER_FLAGS,
        );
        if let Some(spec) = spec {
            actors.set_spec(hunter, spec);
        }
        let priest = unit(&mut actors, "Player-2", "Ulvara-Emberfall-EU", PLAYER_FLAGS);
        let boss = unit(
            &mut actors,
            "Creature-0-1-1-1-9-01",
            "Ula'tek",
            HOSTILE_FLAGS,
        );
        let mut fight = fight(
            actors,
            vec![
                damage_event(1_000, hunter, boss, CHAOS_STRIKE, 1_000, NOBODY),
                heal_event(2_000, hunter, hunter, 203_783, 300),
                taken(3_000, boss, hunter, 1_216_002, 700),
                interrupt(hunter, boss),
                interrupt(priest, boss),
                damage_event(15_000, hunter, boss, BLADE_DANCE, 500, NOBODY),
            ],
        );
        fight.kind = kind;
        fight.setups.extend(setup.map(|s| (hunter, s)));
        (fight, hunter)
    }

    fn overview(
        (fight, player): &(Fight, ActorId),
        filter: FilterDto,
        game: DataGame,
        setup_supported: bool,
    ) -> PlayerOverviewDto {
        crate::player_overview(
            fight,
            &Curated::bundled(),
            *player,
            filter,
            game,
            setup_supported,
        )
        .unwrap()
    }

    fn logged(dto: &PlayerOverviewDto) -> &SetupDto {
        match &dto.setup {
            SetupStateDto::Logged(setup) => setup,
            other => panic!("no setup: {other:?}"),
        }
    }

    #[test]
    fn boss_pull_setup_is_logged_at_pull_start() {
        let head = GearItem {
            gems: vec![(213_743, 658)],
            ..item(0)
        };
        let weapon = GearItem {
            enchants: [7_364, 0, 0],
            ..item(15)
        };
        let raid = raid(
            FightKind::Pull,
            Some(HAVOC),
            Some(setup(
                120,
                "12/11/2026 19:41:02.000",
                vec![head, weapon, item(17)],
            )),
        );
        let setup = overview(&raid, whole(), DataGame::Retail, true);
        let setup = logged(&setup);
        assert_eq!(setup.snapshot, SnapshotDto::PullStart);
        assert_eq!(setup.layout_key, Some(HAVOC));
        assert_eq!(
            setup.gear,
            vec![
                GearDto {
                    slot: GearSlotDto::Head,
                    item_id: 212_000,
                    item_level: 639,
                    enchant_ids: [0; 3],
                    gems: vec![GemDto {
                        item_id: 213_743,
                        item_level: 658
                    }],
                },
                GearDto {
                    slot: GearSlotDto::MainHand,
                    item_id: 212_015,
                    item_level: 639,
                    enchant_ids: [7_364, 0, 0],
                    gems: Vec::new(),
                },
                GearDto {
                    slot: GearSlotDto::Tabard,
                    item_id: 212_017,
                    item_level: 639,
                    enchant_ids: [0; 3],
                    gems: Vec::new(),
                },
            ]
        );
        assert_eq!(
            setup.talents,
            vec![TalentPickDto {
                node: 90_912,
                entry: 112_853,
                rank: 1
            }]
        );
    }

    #[test]
    fn trash_pull_setup_names_when_it_was_logged() {
        let raid = raid(
            FightKind::Combat,
            Some(HAVOC),
            Some(setup(-75_000, "12/11/2026 19:39:12.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Retail, true);
        assert_eq!(
            logged(&dto).snapshot,
            SnapshotDto::Before {
                unix_ms: 1_797_017_952_000
            }
        );
    }

    #[test]
    fn run_setup_is_the_key_start_even_when_logged_before_it() {
        let raid = raid(
            FightKind::Run,
            Some(HAVOC),
            Some(setup(-40, "12/11/2026 19:39:12.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Retail, true);
        assert_eq!(logged(&dto).snapshot, SnapshotDto::KeyStart);
    }

    #[test]
    fn forever_gear_has_a_ranged_slot() {
        let raid = raid(
            FightKind::Pull,
            None,
            Some(setup(
                0,
                "12/11/2026 19:41:02.000",
                (0..19).map(item).collect(),
            )),
        );
        let dto = overview(&raid, whole(), DataGame::Forever, true);
        let slots: Vec<GearSlotDto> = logged(&dto).gear.iter().map(|g| g.slot).collect();
        assert_eq!(slots.len(), 19);
        assert_eq!(
            (slots[16], slots[17], slots[18]),
            (
                GearSlotDto::OffHand,
                GearSlotDto::Ranged,
                GearSlotDto::Tabard
            )
        );
    }

    fn keys(setup: &SetupDto) -> Vec<StatKey> {
        setup.stats.iter().map(|s| s.key).collect()
    }

    #[test]
    fn forever_stats_list_only_its_stats() {
        let raid = raid(
            FightKind::Pull,
            None,
            Some(setup(0, "12/11/2026 19:41:02.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Forever, true);
        let setup = logged(&dto);
        assert_eq!(
            keys(setup),
            [
                StatKey::Strength,
                StatKey::Agility,
                StatKey::Stamina,
                StatKey::Intellect,
                StatKey::Crit,
                StatKey::Armor
            ]
        );
        assert!(setup.stats.iter().all(|s| !s.primary));
    }

    #[test]
    fn retail_stats_lead_with_the_spec_primary() {
        let raid = raid(
            FightKind::Pull,
            Some(HAVOC),
            Some(setup(0, "12/11/2026 19:41:02.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Retail, true);
        let setup = logged(&dto);
        assert_eq!(
            keys(setup),
            [
                StatKey::Agility,
                StatKey::Stamina,
                StatKey::Crit,
                StatKey::Haste,
                StatKey::Mastery,
                StatKey::Versatility,
                StatKey::Avoidance,
                StatKey::Leech,
                StatKey::Speed,
                StatKey::Armor
            ]
        );
        let primaries: Vec<bool> = setup.stats.iter().map(|s| s.primary).collect();
        assert_eq!(primaries[..2], [true, false]);
        assert_eq!(primaries.iter().filter(|&&p| p).count(), 1);
        assert_eq!(setup.stats[0].values, [41_000]);
        assert_eq!(setup.stats[2].values, [10, 11, 12]);
    }

    #[test]
    fn retail_stats_of_an_unknown_spec_list_every_primary_stat() {
        let raid = raid(
            FightKind::Pull,
            None,
            Some(setup(0, "12/11/2026 19:41:02.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Retail, true);
        let setup = logged(&dto);
        assert_eq!(
            keys(setup)[..4],
            [
                StatKey::Strength,
                StatKey::Agility,
                StatKey::Intellect,
                StatKey::Stamina
            ]
        );
        assert!(setup.stats.iter().all(|s| !s.primary));
    }

    #[test]
    fn classic_era_setup_is_unsupported() {
        let raid = raid(
            FightKind::Pull,
            None,
            Some(setup(0, "12/11/2026 19:41:02.000", Vec::new())),
        );
        let dto = overview(&raid, whole(), DataGame::Retail, false);
        assert_eq!(dto.setup, SetupStateDto::Unsupported);
        assert_eq!(dto.damage.total, 1_500);
    }

    #[test]
    fn player_without_snapshot_has_missing_setup() {
        let raid = raid(FightKind::Pull, Some(HAVOC), None);
        let dto = overview(&raid, whole(), DataGame::Retail, true);
        assert_eq!(dto.setup, SetupStateDto::Missing);
        let ability_amounts =
            |b: &SpellBreakdownDto<OverviewAbilityDto>| -> (u64, Vec<(SpellId, i64)>) {
                (
                    b.total,
                    b.rows
                        .iter()
                        .map(|r| (r.row.spell_id, r.row.amount))
                        .collect(),
                )
            };
        let taken_amounts = |b: &SpellBreakdownDto<TakenSpellDto>| -> (u64, Vec<(SpellId, u64)>) {
            (
                b.total,
                b.rows.iter().map(|r| (r.spell_id, r.amount)).collect(),
            )
        };
        assert_eq!(
            ability_amounts(&dto.damage),
            (1_500, vec![(CHAOS_STRIKE, 1_000), (BLADE_DANCE, 500)])
        );
        assert_eq!(ability_amounts(&dto.healing), (300, vec![(203_783, 300)]));
        assert_eq!(taken_amounts(&dto.taken), (700, vec![(1_216_002, 700)]));
        assert_eq!(dto.interrupts.len(), 1, "only the player's own kick");
        assert_eq!(dto.spec_name.as_deref(), Some("Havoc Demon Hunter"));
    }

    #[test]
    fn breakdowns_follow_the_time_range() {
        let raid = raid(FightKind::Pull, Some(HAVOC), None);
        let first_ten_seconds = FilterDto {
            end_ms: Some(10_000),
            ..whole()
        };
        let dto = overview(&raid, first_ten_seconds, DataGame::Retail, true);
        assert_eq!(dto.damage.total, 1_000);
    }

    #[test]
    fn reattributed_breakdown_keeps_the_unmatched_row() {
        let (mut fight, hunter) = raid(FightKind::Pull, Some(HAVOC), None);
        let boss = fight.events[0].target;
        let evoker = unit(
            &mut fight.actors,
            "Player-3",
            "Speronis-Stonevale-EU",
            PLAYER_FLAGS,
        );
        fight.actors.set_spec(evoker, 1473);
        fight
            .events
            .push(damage_event(1_003, hunter, boss, 395_152, 30, evoker));
        fight.events.sort_by_key(|e| e.t);
        let reattributed = FilterDto {
            attribution: AttributionDto::Reattributed,
            ..whole()
        };
        let dto = overview(&(fight, hunter), reattributed, DataGame::Retail, true);
        assert!(dto.damage.rows.iter().any(|r| r.row.spell_id == NO_SPELL));
        let rows: i64 = dto.damage.rows.iter().map(|r| r.row.amount).sum();
        assert_eq!(rows, dto.damage.total as i64);
    }

    #[test]
    fn damage_taken_lists_every_spell() {
        let (mut fight, hunter) = raid(FightKind::Pull, Some(HAVOC), None);
        let boss = fight.events[0].target;
        fight
            .events
            .extend((1..=7).map(|n| taken(4_000 + n, boss, hunter, 1_300_000 + n as SpellId, 100)));
        let dto = overview(&(fight, hunter), whole(), DataGame::Retail, true);
        assert_eq!(dto.taken.rows.len(), 8);
        assert_eq!(dto.taken.total, 1_400);
    }

    #[test]
    fn setup_table_has_a_row_per_player_with_the_overview_setup() {
        let (fight, hunter) = raid(
            FightKind::Pull,
            Some(HAVOC),
            Some(setup(1_000, "12/11/2026 19:41:02.000", vec![item(1)])),
        );
        let priest = fight.actors.players().find(|a| a.id != hunter).unwrap().id;
        let table = setup_table_dto(&fight, DataGame::Retail, true);
        assert_eq!(table.rows.len(), 2);
        let with = table.rows.iter().find(|r| r.actor_id == hunter).unwrap();
        assert!(matches!(with.setup, SetupStateDto::Logged(_)));
        assert_eq!(
            with.setup,
            setup_state(&fight, hunter, DataGame::Retail, true)
        );
        assert_eq!(with.class_name.as_deref(), Some("Demon Hunter"));
        let without = table.rows.iter().find(|r| r.actor_id == priest).unwrap();
        assert_eq!(without.setup, SetupStateDto::Missing);
    }

    #[test]
    fn setup_table_rows_are_unsupported_without_setups() {
        let (fight, _) = raid(FightKind::Pull, Some(HAVOC), None);
        let table = setup_table_dto(&fight, DataGame::Retail, false);
        assert_eq!(table.rows.len(), 2);
        assert!(
            table
                .rows
                .iter()
                .all(|r| r.setup == SetupStateDto::Unsupported)
        );
    }
}
