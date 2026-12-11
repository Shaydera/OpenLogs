//! Typed view of one combat log line. All strings borrow from the line.

use crate::Timestamp;

/// GUID WoW writes for an empty unit slot (e.g. the source of environmental damage).
pub const NULL_GUID: &str = "0000000000000000";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogLine<'a> {
    pub timestamp: Timestamp,
    pub event: Event<'a>,
}

// Events are short-lived stack values on the per-line hot path; boxing the large combat
// variant would cost one heap allocation per line.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event<'a> {
    CombatLogVersion {
        version: u32,
        advanced: bool,
        build: &'a str,
        project_id: Option<u32>,
    },
    ZoneChange {
        zone_id: u32,
        name: &'a str,
        difficulty: u32,
    },
    MapChange {
        ui_map_id: u32,
        name: &'a str,
        max_x: f32,
        min_x: f32,
        max_y: f32,
        min_y: f32,
    },
    WorldMarkerPlaced {
        instance_id: u32,
        marker: u8,
        x: f32,
        y: f32,
    },
    WorldMarkerRemoved {
        marker: u8,
    },
    EncounterStart(EncounterStart<'a>),
    EncounterEnd(EncounterEnd<'a>),
    ChallengeModeStart(ChallengeModeStart<'a>),
    ChallengeModeEnd(ChallengeModeEnd),
    CombatantInfo(CombatantInfo<'a>),
    Combat(CombatEvent<'a>),
    /// A well-formed line whose event the parser does not model (emotes, stagger, …).
    Unhandled {
        name: &'a str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncounterStart<'a> {
    pub encounter_id: u32,
    pub name: &'a str,
    pub difficulty: u32,
    pub group_size: u32,
    pub instance_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncounterEnd<'a> {
    pub encounter_id: u32,
    pub name: &'a str,
    pub difficulty: u32,
    pub group_size: u32,
    pub success: bool,
    pub duration_ms: u32,
}

/// Start of a Mythic+ run:
/// `CHALLENGE_MODE_START,"Zone",instanceID,challengeModeID,keystoneLevel,[affixIDs]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChallengeModeStart<'a> {
    pub zone_name: &'a str,
    pub instance_id: u32,
    pub challenge_mode_id: u32,
    pub keystone_level: u32,
    /// The affix list as logged, e.g. `[10,147,9]`; empty when the line has none.
    pub affixes: &'a str,
}

impl ChallengeModeStart<'_> {
    /// Affix IDs in log order; entries that are not numbers are skipped.
    pub fn affix_ids(&self) -> Vec<u32> {
        self.affixes
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .filter_map(|id| id.trim().parse().ok())
            .collect()
    }
}

/// End of a Mythic+ run: `CHALLENGE_MODE_END,instanceID,success,keystoneLevel,totalTimeMs`.
/// Newer patches append more fields; they are ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChallengeModeEnd {
    pub instance_id: u32,
    pub success: bool,
    pub keystone_level: u32,
    pub total_time_ms: u64,
}

/// Player snapshot written right after `ENCOUNTER_START`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatantInfo<'a> {
    pub guid: &'a str,
    pub faction: u32,
    pub spec_id: u32,
    /// As logged, `[(node,entry,rank),…]`; empty when the line has none.
    pub talents: &'a str,
    /// `None` when any stat field is missing or not a number.
    pub stats: Option<CombatantStats>,
    /// As logged, `[(item,level,(enchants),(bonuses),(gems)),…]`; empty when the line has none.
    pub gear: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CombatantStats {
    pub strength: u32,
    pub agility: u32,
    pub stamina: u32,
    pub intellect: u32,
    /// Fields 7-10; not named yet (retail logs zeros, Forever a value in the first).
    pub after_intellect: [u32; 4],
    pub crit: [u32; 3],
    pub speed: u32,
    pub leech: u32,
    pub haste: [u32; 3],
    pub avoidance: u32,
    pub mastery: u32,
    pub versatility: [u32; 3],
    pub armor: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TalentPick {
    pub node: u32,
    pub entry: u32,
    pub rank: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GearSlot<'a> {
    /// Position in the logged list, from 0.
    pub position: u8,
    pub item_id: u32,
    pub item_level: u32,
    pub enchants: [u32; 3],
    pub bonus_ids: &'a str,
    pub gems: &'a str,
}

/// Contents of each top-level `(…)` group, nested groups kept inside.
fn groups(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let open = rest.find('(')?;
        let mut depth = 0;
        for (offset, c) in rest[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let inner = &rest[open + 1..open + offset];
                        rest = &rest[open + offset + 1..];
                        return Some(inner);
                    }
                }
                _ => {}
            }
        }
        None
    })
}

fn numbers(text: &str) -> impl Iterator<Item = u32> + '_ {
    text.split(',').filter_map(|part| part.trim().parse().ok())
}

impl<'a> CombatantInfo<'a> {
    /// `(node, rank)` of each talent.
    pub fn talents(&self) -> impl Iterator<Item = (u32, u32)> + 'a {
        self.talent_picks().map(|pick| (pick.node, pick.rank))
    }

    pub fn talent_picks(&self) -> impl Iterator<Item = TalentPick> + 'a {
        groups(self.talents).filter_map(|group| {
            let mut values = numbers(group);
            Some(TalentPick {
                node: values.next()?,
                entry: values.next()?,
                rank: values.next()?,
            })
        })
    }

    /// Every logged slot, empty ones (item 0) left out.
    pub fn gear(&self) -> impl Iterator<Item = GearSlot<'a>> + 'a {
        groups(self.gear)
            .enumerate()
            .filter_map(|(position, slot)| GearSlot::parse(position as u8, slot))
            .filter(|slot| slot.item_id != 0)
    }
}

impl<'a> GearSlot<'a> {
    fn parse(position: u8, slot: &'a str) -> Option<Self> {
        let mut head = slot.splitn(3, ',');
        let item_id = head.next()?.trim().parse().ok()?;
        let item_level = head.next()?.trim().parse().ok()?;
        let mut lists = groups(head.next().unwrap_or(""));
        let mut enchants = [0; 3];
        for (target, value) in enchants.iter_mut().zip(numbers(lists.next().unwrap_or(""))) {
            *target = value;
        }
        Some(Self {
            position,
            item_id,
            item_level,
            enchants,
            bonus_ids: lists.next().unwrap_or(""),
            gems: lists.next().unwrap_or(""),
        })
    }
}

impl GearSlot<'_> {
    /// `(gem item, gem item level)` pairs.
    pub fn gems(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let mut values = numbers(self.gems);
        std::iter::from_fn(move || Some((values.next()?, values.next()?)))
    }
}

/// `COMBATLOG_OBJECT_*` bits of a unit's flags.
pub mod unit_flags {
    pub const TYPE_PET: u32 = 0x1000;
    pub const TYPE_GUARDIAN: u32 = 0x2000;
    /// Affiliation mine | party | raid.
    pub const AFFILIATION_GROUP: u32 = 0x7;
    pub const REACTION_FRIENDLY: u32 = 0x10;
    pub const REACTION_NEUTRAL: u32 = 0x20;
    pub const REACTION_HOSTILE: u32 = 0x40;
    pub const CONTROL_NPC: u32 = 0x200;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit<'a> {
    pub guid: &'a str,
    /// `None` when the log writes `nil`.
    pub name: Option<&'a str>,
    pub flags: u32,
    pub raid_flags: u32,
}

impl Unit<'_> {
    pub fn is_empty(&self) -> bool {
        self.guid == NULL_GUID
    }

    pub fn is_player(&self) -> bool {
        self.guid.starts_with("Player-")
    }

    /// `COMBATLOG_OBJECT_REACTION_HOSTILE`.
    pub fn is_hostile(&self) -> bool {
        self.flags & unit_flags::REACTION_HOSTILE != 0
    }

    /// Affiliation mine, party or raid.
    pub fn in_group(&self) -> bool {
        self.flags & unit_flags::AFFILIATION_GROUP != 0
    }

    /// A player, or a pet or guardian, of the logging player's group.
    pub fn is_group_combatant(&self) -> bool {
        self.in_group()
            && (self.is_player()
                || self.flags & (unit_flags::TYPE_PET | unit_flags::TYPE_GUARDIAN) != 0)
    }

    /// An NPC-controlled, hostile or neutral unit outside our group.
    pub fn is_enemy_npc(&self) -> bool {
        !self.is_player()
            && !self.in_group()
            && self.flags & unit_flags::CONTROL_NPC != 0
            && self.flags & (unit_flags::REACTION_HOSTILE | unit_flags::REACTION_NEUTRAL) != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spell<'a> {
    pub id: u32,
    pub name: &'a str,
    pub school: u32,
}

/// The 19-field advanced logging block. It describes `info_guid`, which is the source
/// for some events and the target for others, so always compare GUIDs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdvancedInfo<'a> {
    pub info_guid: &'a str,
    /// Owner of a pet or guardian; `None` for everything else.
    pub owner_guid: Option<&'a str>,
    pub current_hp: u64,
    pub max_hp: u64,
    /// `|`-separated lists with one entry per power the unit has (e.g. `9|0`).
    pub power_types: &'a str,
    pub current_powers: &'a str,
    pub max_powers: &'a str,
    pub x: f32,
    pub y: f32,
    pub ui_map_id: u32,
    pub facing: f32,
    /// Item level for players, unit level for NPCs.
    pub level: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub power_type: i32,
    pub current: i64,
    pub max: i64,
}

impl<'a> AdvancedInfo<'a> {
    /// Powers of the unit; entries that fail to parse are skipped.
    pub fn powers(&self) -> impl Iterator<Item = Power> + 'a {
        let (types, currents, maxes) = (self.power_types, self.current_powers, self.max_powers);
        types
            .split('|')
            .zip(currents.split('|'))
            .zip(maxes.split('|'))
            .filter_map(|((power_type, current), max)| {
                Some(Power {
                    power_type: power_type.parse().ok()?,
                    current: current.parse().ok()?,
                    max: max.parse().ok()?,
                })
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatEvent<'a> {
    /// Raw subevent name, e.g. `SPELL_PERIODIC_DAMAGE_SUPPORT`.
    pub name: &'a str,
    pub source: Unit<'a>,
    pub target: Unit<'a>,
    /// The spell prefix; `None` for melee swings, environmental damage and deaths.
    /// For `SPELL_ABSORBED` it is the attacking spell, if any.
    pub spell: Option<Spell<'a>>,
    pub advanced: Option<AdvancedInfo<'a>>,
    pub kind: CombatKind<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CombatKind<'a> {
    Damage(Damage<'a>),
    Missed(Missed<'a>),
    Heal(Heal<'a>),
    Absorbed(Absorbed<'a>),
    HealAbsorbed(HealAbsorbed<'a>),
    Energize(Energize),
    CastStart,
    CastSuccess,
    CastFailed {
        reason: &'a str,
    },
    Aura(AuraChange<'a>),
    Interrupt {
        interrupted: Spell<'a>,
    },
    Dispel {
        removed: Spell<'a>,
        aura_type: AuraType,
    },
    Stolen {
        removed: Spell<'a>,
        aura_type: AuraType,
    },
    Summon,
    Create,
    Resurrect,
    Instakill,
    EmpowerStart,
    EmpowerEnd {
        stage: u32,
    },
    EmpowerInterrupt {
        stage: u32,
    },
    UnitDied {
        unconscious: bool,
    },
    UnitDestroyed,
    PartyKill,
}

/// How damage was dealt. `Swing` and `SwingLanded` describe the same melee hit from the
/// attacker's and the victim's side, so count only one of them; some hits are logged only as
/// `SwingLanded`. Augmentation support for melee exists only as `SWING_DAMAGE_LANDED_SUPPORT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageVia {
    Swing,
    SwingLanded,
    Range,
    Spell,
    Periodic,
    Building,
    Environmental,
    Split,
    Shield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damage<'a> {
    pub via: DamageVia,
    /// `Falling`, `Lava`, … for environmental damage.
    pub environmental_type: Option<&'a str>,
    pub amount: u64,
    pub base_amount: u64,
    pub overkill: u64,
    pub school: u32,
    pub resisted: u64,
    pub blocked: u64,
    pub absorbed: u64,
    pub critical: bool,
    pub glancing: bool,
    pub crushing: bool,
    /// Augmentation Evoker GUID on `*_SUPPORT` events. `amount` is then the Evoker's
    /// share of a hit that the source has already logged in full.
    pub supporter: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Missed<'a> {
    pub via: DamageVia,
    /// `ABSORB`, `PARRY`, `IMMUNE`, …
    pub miss_type: &'a str,
    pub offhand: bool,
    /// Present for partial misses (`ABSORB`, `BLOCK`, `RESIST`).
    pub amount_missed: Option<u64>,
    pub critical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealVia {
    Direct,
    Periodic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heal<'a> {
    pub via: HealVia,
    pub amount: u64,
    pub base_amount: u64,
    pub overheal: u64,
    pub absorbed: u64,
    pub critical: bool,
    /// Augmentation Evoker GUID on `*_SUPPORT` events.
    pub supporter: Option<&'a str>,
}

/// `SPELL_ABSORBED[_SUPPORT]`: the event's source attacked its target, and the
/// `absorber`'s `absorb_spell` prevented `amount`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Absorbed<'a> {
    pub absorber: Unit<'a>,
    pub absorb_spell: Spell<'a>,
    pub amount: u64,
    pub critical: bool,
    pub supporter: Option<&'a str>,
}

/// `SPELL_HEAL_ABSORBED`: the event's spell, a heal absorb its source put on its target, took
/// `amount` of `healer`'s `heal_spell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealAbsorbed<'a> {
    pub healer: Unit<'a>,
    pub heal_spell: Spell<'a>,
    pub amount: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Energize {
    pub periodic: bool,
    pub amount: f64,
    pub over_energize: f64,
    pub power_type: i32,
    pub max_power: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuraType {
    Buff,
    Debuff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuraAction {
    Applied,
    Removed,
    Refresh,
    AppliedDose,
    RemovedDose,
    Broken,
    BrokenSpell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuraChange<'a> {
    pub action: AuraAction,
    pub aura_type: AuraType,
    /// New stack count for `AppliedDose` / `RemovedDose`.
    pub stacks: Option<u32>,
    /// The spell that broke the aura for `BrokenSpell`.
    pub broken_by: Option<Spell<'a>>,
}
