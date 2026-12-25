use std::collections::{HashMap, HashSet};

use crate::actors::{ActorId, ActorKind};
use crate::fight::{EventKind, Fight};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    Player,
    /// Pets, guardians, totems and friendly NPCs.
    Pet,
    Boss,
    /// Hostile units no player owns, other than the bosses.
    Add,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayUnit {
    pub actor: ActorId,
    pub name: String,
    pub kind: UnitKind,
    pub spec_id: Option<u32>,
    pub spec_icon: Option<String>,
    pub class_id: Option<u32>,
    pub owner: Option<ActorId>,
    pub npc_id: Option<u32>,
    /// The visible adds of one name are numbered from 1 in the order they were first positioned.
    pub add_number: Option<u32>,
    /// An invisible helper that only casts for a boss; its position is where its effects start.
    pub unseen: bool,
}

/// The replay's units, and each actor's kind for the lookups of the other parts.
pub(super) struct Roster {
    pub units: Vec<ReplayUnit>,
    kinds: Vec<Option<UnitKind>>,
}

impl Roster {
    pub fn new(fight: &Fight, bosses: &[ActorId]) -> Self {
        let mut first_seen: HashMap<ActorId, usize> = HashMap::new();
        for sample in &fight.positions {
            let next = first_seen.len();
            first_seen.entry(sample.actor).or_insert(next);
        }
        let gone = killed_before_pull(fight);
        let mut units: Vec<ReplayUnit> = fight
            .actors
            .iter()
            .filter(|actor| {
                actor.kind == ActorKind::Player
                    || (first_seen.contains_key(&actor.id) && !gone.contains(&actor.id))
            })
            .map(|actor| {
                let kind = if actor.kind == ActorKind::Player {
                    UnitKind::Player
                } else if bosses.contains(&actor.id) {
                    UnitKind::Boss
                } else if actor.is_hostile() && fight.actors.credited_player(actor.id).is_none() {
                    UnitKind::Add
                } else {
                    UnitKind::Pet
                };
                ReplayUnit {
                    actor: actor.id,
                    name: actor.name.clone().unwrap_or_default(),
                    kind,
                    spec_id: actor.spec_id,
                    spec_icon: actor.shown_spec().map(|spec| spec.icon.to_string()),
                    class_id: actor.class(),
                    owner: actor.owner,
                    npc_id: actor.npc_id(),
                    add_number: None,
                    unseen: false,
                }
            })
            .collect();
        mark_unseen(fight, &mut units);
        number_adds(&mut units, &first_seen);
        let mut kinds = vec![None; fight.actors.len() + 1];
        for unit in &units {
            kinds[unit.actor as usize] = Some(unit.kind);
        }
        Self { units, kinds }
    }

    pub fn kind(&self, actor: ActorId) -> Option<UnitKind> {
        self.kinds.get(actor as usize).copied().flatten()
    }
}

/// Units that died before the pull and never moved after it: trash cleared in the prelude, which
/// would otherwise lie as a corpse for the whole pull.
fn killed_before_pull(fight: &Fight) -> HashSet<ActorId> {
    let moved_in_pull: HashSet<ActorId> = fight
        .positions
        .iter()
        .filter(|sample| sample.t >= 0)
        .map(|sample| sample.actor)
        .collect();
    fight
        .events
        .iter()
        .filter(|event| {
            event.t < 0
                && matches!(event.kind, EventKind::Died { unconscious: false })
                && !moved_in_pull.contains(&event.target)
        })
        .map(|event| event.target)
        .collect()
}

fn number_adds(units: &mut [ReplayUnit], first_seen: &HashMap<ActorId, usize>) {
    let mut adds: Vec<&mut ReplayUnit> = units
        .iter_mut()
        .filter(|unit| unit.kind == UnitKind::Add && !unit.unseen)
        .collect();
    adds.sort_by_key(|unit| first_seen.get(&unit.actor).copied());
    let mut per_name: HashMap<String, u32> = HashMap::new();
    for add in adds {
        let number = per_name.entry(add.name.clone()).or_default();
        *number += 1;
        add.add_number = Some(*number);
    }
}

/// Movement below this is rounding in the log.
const MOVED_YD: f32 = 0.5;

/// The log lists the helpers a boss casts its effects through like any other enemy. No player ever
/// does anything to them, they never move, and that holds for all of their kind.
fn mark_unseen(fight: &Fight, units: &mut [ReplayUnit]) {
    let mut casters = HashSet::new();
    let mut visible: HashSet<ActorId> = fight.raid_markers.iter().map(|m| m.actor).collect();
    for event in &fight.events {
        if matches!(event.kind, EventKind::CastStart | EventKind::CastSuccess) {
            casters.insert(event.source);
        }
        if matches!(event.kind, EventKind::Died { .. })
            || fight.actors.credited_player(event.source).is_some()
        {
            visible.insert(event.target);
        }
    }
    let mut places: HashMap<ActorId, (f32, f32)> = HashMap::new();
    for sample in &fight.positions {
        let (x, y) = *places.entry(sample.actor).or_insert((sample.x, sample.y));
        if (sample.x - x).hypot(sample.y - y) > MOVED_YD {
            visible.insert(sample.actor);
        }
    }
    let visible_kinds: HashSet<u32> = (fight.actors.iter())
        .filter(|actor| visible.contains(&actor.id))
        .filter_map(|actor| actor.npc_id())
        .collect();
    for unit in units {
        unit.unseen = unit.kind == UnitKind::Add
            && casters.contains(&unit.actor)
            && unit.npc_id.is_some_and(|npc| !visible_kinds.contains(&npc));
    }
}
