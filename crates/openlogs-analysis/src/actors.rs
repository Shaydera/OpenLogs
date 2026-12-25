use std::collections::HashMap;

use openlogs_gamedata::Role;
use openlogs_parser::unit_flags::{
    AFFILIATION_GROUP, CONTROL_NPC, REACTION_FRIENDLY, REACTION_HOSTILE, TYPE_GUARDIAN, TYPE_PET,
};
use openlogs_parser::{NULL_GUID, Unit};

/// Index into [`Actors`]. [`NOBODY`] stands for an empty unit slot.
pub type ActorId = u32;
pub const NOBODY: ActorId = 0;

/// Owner chains longer than this are treated as broken (cycles, bad data).
const MAX_OWNER_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    Nobody,
    Player,
    /// Pets, guardians, totems and any NPC with a known owner.
    Pet,
    Npc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub id: ActorId,
    pub guid: String,
    pub name: Option<String>,
    pub kind: ActorKind,
    /// Latest unit flags seen for this actor.
    pub flags: u32,
    /// Lines that logged this actor hostile, and lines that did not.
    hostile_lines: u32,
    other_lines: u32,
    /// Logged as an NPC-controlled friendly unit on a line outside the logging player's turns.
    logged_friendly: bool,
    fought_group: bool,
    /// Direct owner (summoner) of a pet or guardian.
    pub owner: Option<ActorId>,
    /// From `COMBATANT_INFO`, players only.
    pub spec_id: Option<u32>,
    /// From the player's own casts, for players without a known spec; see [`Actor::class`].
    pub class_id: Option<u32>,
    /// Largest item level the advanced block reported; players only.
    pub item_level: Option<u32>,
    /// Largest max HP the advanced block reported; players only.
    pub max_hp: Option<u64>,
    /// The talent tree a player of a game without specs put most points into; see
    /// [`crate::assign_talent_specs`].
    pub talent_spec: Option<TalentSpec>,
}

/// A talent tree as a player's spec, with their role in this pull.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalentSpec {
    pub tree_id: u32,
    pub name: String,
    pub icon: String,
    pub role: Role,
}

/// The spec a player is shown with: their spec, else their talent spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownSpec<'a> {
    pub name: &'a str,
    pub icon: &'a str,
    pub role: Role,
}

impl Actor {
    pub fn is_hostile(&self) -> bool {
        self.flags & REACTION_HOSTILE != 0
    }

    pub fn npc_id(&self) -> Option<u32> {
        let mut parts = self.guid.split('-');
        let kind = parts.next()?;
        (kind == "Creature" || kind == "Vehicle")
            .then(|| parts.nth(4)?.parse().ok())
            .flatten()
    }

    /// Hostile on most of the lines it appeared on. Mechanics that turn the logging player
    /// against the raid log enemies as friendly for a few seconds.
    pub fn mostly_hostile(&self) -> bool {
        self.hostile_lines > self.other_lines
    }

    /// The spec's class, else the class the player's casts belong to.
    pub fn class(&self) -> Option<u32> {
        self.spec_class().or(self.class_id)
    }

    pub fn spec_class(&self) -> Option<u32> {
        spec_class(self.spec_id)
    }

    pub fn shown_spec(&self) -> Option<ShownSpec<'_>> {
        match self.spec_id.and_then(openlogs_gamedata::spec) {
            Some(spec) => Some(ShownSpec {
                name: &spec.name,
                icon: &spec.icon,
                role: spec.role,
            }),
            None => self.talent_spec.as_ref().map(|spec| ShownSpec {
                name: &spec.name,
                icon: &spec.icon,
                role: spec.role,
            }),
        }
    }

    /// Belongs to the logging player's group (mine, party or raid) and is not hostile.
    pub fn is_friendly(&self) -> bool {
        self.flags & AFFILIATION_GROUP != 0 && !self.is_hostile()
    }
}

/// The class of a spec the game data knows; a spec of 0 (none chosen) or an unknown one has
/// none, so the class then comes from casts.
pub fn spec_class(spec_id: Option<u32>) -> Option<u32> {
    spec_id
        .and_then(openlogs_gamedata::spec)
        .map(|spec| spec.class_id)
}

/// An NPC-controlled unit logged friendly: how enemies look while the logging player is turned
/// against the raid.
pub(crate) fn npc_logged_friendly(unit: &Unit<'_>) -> bool {
    !unit.is_player() && unit.flags & CONTROL_NPC != 0 && unit.flags & REACTION_FRIENDLY != 0
}

/// Every unit seen in a fight, interned by GUID. Index 0 is [`NOBODY`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actors {
    list: Vec<Actor>,
    by_guid: HashMap<String, ActorId>,
}

impl Default for Actors {
    fn default() -> Self {
        Self::new()
    }
}

impl Actors {
    pub fn new() -> Self {
        Self {
            list: vec![Actor {
                id: NOBODY,
                guid: NULL_GUID.to_string(),
                name: None,
                kind: ActorKind::Nobody,
                flags: 0,
                hostile_lines: 0,
                other_lines: 0,
                logged_friendly: false,
                fought_group: false,
                owner: None,
                spec_id: None,
                class_id: None,
                item_level: None,
                max_hp: None,
                talent_spec: None,
            }],
            by_guid: HashMap::new(),
        }
    }

    /// The same ids, GUIDs, names and kinds, without the facts that belong to one pull.
    pub fn carried_over(&self) -> Actors {
        let mut carried = self.clone();
        for actor in &mut carried.list {
            actor.flags = 0;
            actor.hostile_lines = 0;
            actor.other_lines = 0;
            actor.logged_friendly = false;
            actor.fought_group = false;
            actor.owner = None;
            actor.spec_id = None;
            actor.class_id = None;
            actor.item_level = None;
            actor.max_hp = None;
            actor.talent_spec = None;
        }
        carried
    }

    /// Id for `unit`, created on first sight; refreshes the name (if unknown) and flags and
    /// counts the line's hostility.
    pub fn intern(&mut self, unit: &Unit<'_>) -> ActorId {
        if unit.is_empty() {
            return NOBODY;
        }
        let id = self.intern_guid(unit.guid);
        let actor = &mut self.list[id as usize];
        if actor.name.is_none() {
            actor.name = unit.name.map(str::to_string);
        }
        actor.flags = unit.flags;
        if actor.is_hostile() {
            actor.hostile_lines += 1;
        } else {
            actor.other_lines += 1;
        }
        if actor.kind == ActorKind::Npc && unit.flags & (TYPE_PET | TYPE_GUARDIAN) != 0 {
            actor.kind = ActorKind::Pet;
        }
        id
    }

    /// Id for a bare GUID, e.g. an owner from the advanced logging block.
    pub fn intern_guid(&mut self, guid: &str) -> ActorId {
        if guid.is_empty() || guid == NULL_GUID {
            return NOBODY;
        }
        if let Some(&id) = self.by_guid.get(guid) {
            return id;
        }
        let id = self.list.len() as ActorId;
        self.list.push(Actor {
            id,
            guid: guid.to_string(),
            name: None,
            kind: kind_from_guid(guid),
            flags: 0,
            hostile_lines: 0,
            other_lines: 0,
            logged_friendly: false,
            fought_group: false,
            owner: None,
            spec_id: None,
            class_id: None,
            item_level: None,
            max_hp: None,
            talent_spec: None,
        });
        self.by_guid.insert(guid.to_string(), id);
        id
    }

    pub fn id(&self, guid: &str) -> Option<ActorId> {
        self.by_guid.get(guid).copied()
    }

    pub fn get(&self, id: ActorId) -> &Actor {
        &self.list[id as usize]
    }

    /// All actors except [`NOBODY`].
    pub fn iter(&self) -> impl Iterator<Item = &Actor> {
        self.list.iter().skip(1)
    }

    pub fn players(&self) -> impl Iterator<Item = &Actor> {
        self.iter().filter(|actor| actor.kind == ActorKind::Player)
    }

    pub fn len(&self) -> usize {
        self.list.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Records that `owner` summoned or controls `unit`. The first owner wins; players
    /// are never owned.
    pub fn set_owner(&mut self, unit: ActorId, owner: ActorId) {
        if unit == NOBODY || owner == NOBODY || unit == owner {
            return;
        }
        let actor = &mut self.list[unit as usize];
        if actor.kind == ActorKind::Player || actor.owner.is_some() {
            return;
        }
        actor.owner = Some(owner);
        if actor.kind == ActorKind::Npc {
            actor.kind = ActorKind::Pet;
        }
    }

    pub fn set_spec(&mut self, unit: ActorId, spec_id: u32) {
        if unit != NOBODY {
            self.list[unit as usize].spec_id = Some(spec_id);
        }
    }

    pub(crate) fn set_class(&mut self, unit: ActorId, class_id: Option<u32>) {
        self.list[unit as usize].class_id = class_id;
    }

    pub(crate) fn set_talent_spec(&mut self, unit: ActorId, spec: Option<TalentSpec>) {
        self.list[unit as usize].talent_spec = spec;
    }

    /// Records a player's item level and max HP from an advanced block, keeping the largest.
    pub fn note_advanced(&mut self, unit: ActorId, level: u32, max_hp: u64) {
        let actor = &mut self.list[unit as usize];
        if actor.kind != ActorKind::Player {
            return;
        }
        if level > 0 {
            actor.item_level = Some(actor.item_level.map_or(level, |l| l.max(level)));
        }
        if max_hp > 0 {
            actor.max_hp = Some(actor.max_hp.map_or(max_hp, |m| m.max(max_hp)));
        }
    }

    /// Top of the owner chain; the actor itself if it has no owner.
    pub fn root_owner(&self, id: ActorId) -> ActorId {
        let mut current = id;
        for _ in 0..MAX_OWNER_DEPTH {
            match self.list[current as usize].owner {
                Some(owner) if owner != id => current = owner,
                _ => break,
            }
        }
        current
    }

    /// The player credited for this actor's actions: itself, or the player at the top
    /// of its owner chain.
    pub fn credited_player(&self, id: ActorId) -> Option<ActorId> {
        let root = self.root_owner(id);
        (self.list[root as usize].kind == ActorKind::Player).then_some(root)
    }

    /// A unit that is neither a player nor owned by one.
    pub fn is_unowned_npc(&self, id: ActorId) -> bool {
        !matches!(self.get(id).kind, ActorKind::Player | ActorKind::Nobody)
            && self.credited_player(id).is_none()
    }

    /// An unowned NPC hostile on most of its lines: an enemy for the whole pull.
    pub fn is_enemy(&self, id: ActorId) -> bool {
        self.is_unowned_npc(id) && self.get(id).mostly_hostile()
    }

    /// An unowned NPC that fought the group and was never logged friendly outside the logging
    /// player's turns: it stands against the raid even on lines that log it neutral.
    pub(crate) fn fights_group_unfriendly(&self, id: ActorId) -> bool {
        let actor = self.get(id);
        actor.fought_group && !actor.logged_friendly
    }

    pub(crate) fn note_logged_friendly(&mut self, id: ActorId) {
        self.list[id as usize].logged_friendly = true;
    }

    /// Marks the unowned NPCs on one side of a damage or miss with a player or a player's pet
    /// on the other. Needs the pull's final owners.
    pub(crate) fn note_fought_group(&mut self, source: ActorId, target: ActorId) {
        for (npc, other) in [(source, target), (target, source)] {
            if self.is_unowned_npc(npc) && self.credited_player(other).is_some() {
                self.list[npc as usize].fought_group = true;
            }
        }
    }
}

fn kind_from_guid(guid: &str) -> ActorKind {
    if guid.starts_with("Player-") {
        ActorKind::Player
    } else if guid.starts_with("Pet-") {
        ActorKind::Pet
    } else {
        ActorKind::Npc
    }
}
