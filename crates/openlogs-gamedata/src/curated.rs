use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::specs::spec;

pub const CONSUMABLES_FILE: &str = "consumables.json";
pub const MAJOR_CDS_FILE: &str = "major_cds.json";
pub const DEFENSIVES_FILE: &str = "personal_defensives.json";
pub const ENEMY_DEBUFFS_FILE: &str = "enemy_debuffs.json";
pub const LOCKOUT_DEBUFFS_FILE: &str = "lockout_debuffs.json";
pub const PROCS_FILE: &str = "procs.json";
pub const PHASE_NAMES_FILE: &str = "phase_names.json";
pub const PLAYER_COOLDOWNS_FILE: &str = "player_cooldowns.json";
pub const RAID_FRAME_AURAS_FILE: &str = "raid_frame_auras.json";
pub const RAID_EFFECTS_FILE: &str = "raid_effects.json";
/// Folder in the override directory holding one phase config per encounter.
pub const PHASES_DIR: &str = "phases";
/// Folder in the override directory holding one boss effect list per encounter.
pub const BOSS_EFFECTS_DIR: &str = "boss_effects";

/// Folder in the override directory holding one arena frame per encounter.
pub const ARENA_FRAMES_DIR: &str = "arena_frames";

/// Bundled boss effect lists, one file per encounter.
const BUNDLED_BOSS_EFFECTS: &[&str] = &[include_str!("../data/boss_effects/3455.json")];
/// Bundled arena frames, one file per encounter (`../data/arena_frames/<encounter>.json`).
const BUNDLED_ARENA_FRAMES: &[&str] = &[
    include_str!("../data/arena_frames/3347.json"),
    include_str!("../data/arena_frames/3348.json"),
    include_str!("../data/arena_frames/3349.json"),
    include_str!("../data/arena_frames/3455.json"),
    include_str!("../data/arena_frames/3483.json"),
    include_str!("../data/arena_frames/3484.json"),
    include_str!("../data/arena_frames/3485.json"),
    include_str!("../data/arena_frames/3486.json"),
    include_str!("../data/arena_frames/3487.json"),
    include_str!("../data/arena_frames/3488.json"),
    include_str!("../data/arena_frames/3489.json"),
    include_str!("../data/arena_frames/3490.json"),
    include_str!("../data/arena_frames/3491.json"),
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcSpell {
    pub spell_id: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcList {
    pub version: u32,
    pub procs: Vec<ProcSpell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsumableKind {
    CombatPotion,
    HealthPotion,
    Healthstone,
    /// Shares the potion cooldown: it blocks the health potion but is no defensive itself.
    ManaPotion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CooldownCategory {
    Offensive,
    RaidDefensive,
    Bloodlust,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Consumable {
    pub spell_id: u32,
    pub name: String,
    pub kind: ConsumableKind,
}

/// Fallback for consumables of a newer tier whose spell IDs are not in the list yet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NamePattern {
    pub contains: String,
    pub kind: ConsumableKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConsumableList {
    pub version: u32,
    /// Cooldown of each potion kind; health and combat potions do not block each other (12.x logs).
    pub potion_cooldown_s: u32,
    pub healthstone_cooldown_s: u32,
    pub consumables: Vec<Consumable>,
    pub name_patterns: Vec<NamePattern>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CooldownSpell {
    pub spell_id: u32,
    pub name: String,
    pub class_id: u32,
    /// Spec IDs this entry applies to; empty means every spec of the class.
    #[serde(default)]
    pub specs: Vec<u32>,
    pub category: CooldownCategory,
    /// Length of the effect shown as a bar; 0 for instant effects.
    pub duration_s: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CooldownList {
    pub version: u32,
    pub cooldowns: Vec<CooldownSpell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PersonalDefensive {
    pub spell_id: u32,
    pub name: String,
    pub class_id: u32,
    #[serde(default)]
    pub specs: Vec<u32>,
    /// Untalented cooldown; talents usually shorten it.
    pub cooldown_s: u32,
    /// Every player of the class/spec has it; otherwise it counts once used in the pull.
    pub baseline: bool,
    /// An absorb shield cast on cooldown (Prismatic Barrier): while its cooldown runs after a
    /// cast it was spent, not held back. The death recap lists it; the Overview leaves it out.
    #[serde(default)]
    pub shield: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DefensiveList {
    pub version: u32,
    pub defensives: Vec<PersonalDefensive>,
}

/// What an entry of the player-page catalogue adds to the player page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerCooldownKind {
    /// A rotational cooldown: a cast row after the major cooldowns.
    Rotation,
    /// A short absorb shield: a cast row among the defensives and a buff row with its uptime.
    Shield,
    /// A key proc: a buff row (the entry's ID is the buff's).
    Proc,
    /// A movement or utility spell (Hover, Charge, …) that never stands for the rotation of a spec
    /// without rotation entries; no row of its own.
    Utility,
    /// A tank's active mitigation or defensive buff (Bone Shield, Ironfur): a buff row with its
    /// uptime (the entry's ID is the buff's); a cast row only as a personal defensive.
    Defensive,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PlayerCooldown {
    pub spell_id: u32,
    pub name: String,
    pub class_id: u32,
    /// Spec IDs this entry applies to; empty means every spec of the class.
    #[serde(default)]
    pub specs: Vec<u32>,
    pub kind: PlayerCooldownKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PlayerCooldownList {
    pub version: u32,
    pub spells: Vec<PlayerCooldown>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RaidFrameAura {
    pub spell_id: u32,
    pub name: String,
    /// Lower is shown first.
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RaidFrameAuras {
    pub version: u32,
    pub include: Vec<RaidFrameAura>,
    /// Auras never shown on a raid frame, e.g. permanent encounter debuffs.
    pub exclude: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnemyDebuffKind {
    /// Raises the damage the enemy takes or lowers the damage it deals.
    Amp,
    /// Marks a big damage window.
    Cooldown,
    /// A boss mechanic a player triggers, shown like a hostile debuff.
    Encounter,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EnemyDebuff {
    pub spell_id: u32,
    pub name: String,
    pub kind: EnemyDebuffKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EnemyDebuffList {
    pub version: u32,
    pub debuffs: Vec<EnemyDebuff>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LockoutDebuff {
    pub spell_id: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LockoutDebuffList {
    pub version: u32,
    pub debuffs: Vec<LockoutDebuff>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhaseTrigger {
    /// The pull itself (t = 0).
    Pull,
    /// An enemy starts or finishes casting this spell.
    Cast { spell_id: u32 },
    /// The boss HP (aggregated) drops below this percentage.
    BossHpBelow { percent: u32 },
    /// A unit with this name shows up in an event.
    UnitAppears { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PhaseRule {
    pub name: String,
    pub start: PhaseTrigger,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PhaseConfig {
    pub version: u32,
    pub encounter_id: u32,
    pub phases: Vec<PhaseRule>,
}

/// Names for the auto-detected phases of one encounter (no phase config).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PhaseNames {
    pub encounter_id: u32,
    /// The name of every detected intermission; `None` keeps "Intermission n".
    #[serde(default)]
    pub intermission: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PhaseNameList {
    pub version: u32,
    pub encounters: Vec<PhaseNames>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectTrigger {
    Cast,
    AuraApplied,
    Summon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectAnchor {
    SummonedUnit,
    CasterAtCast,
    FollowsCaster,
    TargetAtCast,
    FollowsTarget,
    /// The log has no position for the effect: the centre of its first recipients.
    EstimatedFromAffected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EffectDuration {
    Fixed {
        ms: u32,
    },
    /// The trigger aura's end, plus `after_ms` for what the log shows landing after it.
    UntilAuraEnd {
        #[serde(default)]
        after_ms: u32,
    },
    UntilChannelEnd,
    UntilUnitGone,
}

fn default_tick_window_ms() -> u32 {
    3000
}

/// Log events that show who an effect reached.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Evidence {
    pub aura_ids: Vec<u32>,
    pub hit_ids: Vec<u32>,
    /// How long a single hit or heal counts a player as affected.
    #[serde(default = "default_tick_window_ms")]
    pub tick_window_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Beneficial,
    Harmful,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectCategory {
    RaidCd,
    Heal,
    BossMechanic,
}

/// An area effect the replay draws as a circle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EffectDef {
    pub spell_ids: Vec<u32>,
    pub name: String,
    pub trigger: EffectTrigger,
    pub anchor: EffectAnchor,
    pub radius_yd: f32,
    pub duration: EffectDuration,
    pub evidence: Evidence,
    pub kind: EffectKind,
    pub category: EffectCategory,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EffectList {
    pub version: u32,
    pub effects: Vec<EffectDef>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BossEffects {
    pub version: u32,
    pub encounter_id: u32,
    pub effects: Vec<EffectDef>,
}

/// The square of the map a boss is fought in, where the replay's view starts.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ArenaFrame {
    pub encounter_id: u32,
    /// 0 where the log gives units no map.
    pub ui_map_id: u32,
    /// Centre in log coordinates.
    pub x: f32,
    pub y: f32,
    pub size_yd: f32,
}

fn load_phase_configs(override_dir: Option<&Path>, warnings: &mut Vec<String>) -> Vec<PhaseConfig> {
    load_encounter_files(
        override_dir,
        PHASES_DIR,
        |c: &PhaseConfig| c.encounter_id,
        warnings,
    )
    .into_iter()
    .map(|(_, config)| config)
    .collect()
}

/// The bundled boss effect lists; an override file replaces the bundled list of its encounter.
fn load_boss_effects(
    override_dir: Option<&Path>,
    bundled: &[&str],
    warnings: &mut Vec<String>,
) -> Vec<BossEffects> {
    let mut lists: Vec<BossEffects> = bundled
        .iter()
        .map(|text| serde_json::from_str(text).expect("bundled boss effect list is valid"))
        .collect();
    let overrides = load_encounter_files(
        override_dir,
        BOSS_EFFECTS_DIR,
        |b: &BossEffects| b.encounter_id,
        warnings,
    );
    for (path, mut list) in overrides {
        list.effects = drawable_effects(list.effects, &path.display().to_string(), warnings);
        lists.retain(|b| b.encounter_id != list.encounter_id);
        lists.push(list);
    }
    lists
}

/// The bundled arena frames; an override file replaces the bundled frame of its encounter.
fn load_arena_frames(
    override_dir: Option<&Path>,
    bundled: &[&str],
    warnings: &mut Vec<String>,
) -> Vec<ArenaFrame> {
    let mut frames: Vec<ArenaFrame> = bundled
        .iter()
        .map(|text| serde_json::from_str(text).expect("bundled arena frame is valid"))
        .collect();
    let overrides = load_encounter_files(
        override_dir,
        ARENA_FRAMES_DIR,
        |f: &ArenaFrame| f.encounter_id,
        warnings,
    );
    for (path, frame) in overrides {
        if !(frame.size_yd.is_finite() && frame.size_yd > 0.0) {
            warnings.push(format!(
                "{} has size_yd {} and was ignored",
                path.display(),
                frame.size_yd
            ));
            continue;
        }
        frames.retain(|f| f.encounter_id != frame.encounter_id);
        frames.push(frame);
    }
    frames
}

/// Drops entries the stage cannot draw: without a trigger spell, or without a positive radius
/// (a negative one makes the canvas throw).
fn drawable_effects(
    effects: Vec<EffectDef>,
    file: &str,
    warnings: &mut Vec<String>,
) -> Vec<EffectDef> {
    effects
        .into_iter()
        .filter(|effect| {
            let problem = if effect.spell_ids.is_empty() {
                "has no spell_ids".to_owned()
            } else if !(effect.radius_yd.is_finite() && effect.radius_yd > 0.0) {
                format!("has radius_yd {}", effect.radius_yd)
            } else {
                return true;
            };
            warnings.push(format!(
                "{file}: effect \"{}\" {problem} and was ignored",
                effect.name
            ));
            false
        })
        .collect()
}

/// Per-encounter files from `<override>/<folder>/*.json` in file-name order, with their paths.
/// Unusable files and further files for an encounter that already has one add a warning.
fn load_encounter_files<T: DeserializeOwned>(
    override_dir: Option<&Path>,
    folder: &str,
    encounter_id: impl Fn(&T) -> u32,
    warnings: &mut Vec<String>,
) -> Vec<(PathBuf, T)> {
    let Some(dir) = override_dir.map(|d| d.join(folder)) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    let mut loaded: Vec<(PathBuf, T)> = Vec::new();
    for path in files {
        let parsed = fs::read_to_string(&path)
            .map_err(|err| err.to_string())
            .and_then(|text| serde_json::from_str::<T>(&text).map_err(|err| err.to_string()));
        match parsed {
            Ok(file)
                if loaded
                    .iter()
                    .any(|(_, other)| encounter_id(other) == encounter_id(&file)) =>
            {
                warnings.push(format!(
                    "{} repeats encounter {} and was ignored",
                    path.display(),
                    encounter_id(&file)
                ))
            }
            Ok(file) => loaded.push((path, file)),
            Err(err) => warnings.push(format!(
                "{} is invalid and was ignored: {err}",
                path.display()
            )),
        }
    }
    loaded
}

/// The curated lists: bundled with the app, each replaceable by a file of the same name
/// in an override folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Curated {
    pub consumables: ConsumableList,
    pub cooldowns: CooldownList,
    pub defensives: DefensiveList,
    pub procs: ProcList,
    /// Rotational cooldowns, shields and key procs of the player page (bundled, overridable).
    pub player_cooldowns: PlayerCooldownList,
    /// Externals and other auras the replay's raid frames show (bundled, overridable).
    pub raid_frame_auras: RaidFrameAuras,
    /// Player debuffs on enemies the replay's enemy frames show (bundled, overridable).
    pub enemy_debuffs: EnemyDebuffList,
    /// Friendly debuffs that only lock out a repeat of a buff (bundled, overridable).
    pub lockout_debuffs: LockoutDebuffList,
    /// Names for auto-detected phases (bundled, overridable).
    pub phase_names: PhaseNameList,
    /// The user's phase configs; none are bundled.
    pub phases: Vec<PhaseConfig>,
    /// Area effects of player spells the replay draws in every fight (bundled, overridable).
    pub effects: Vec<EffectDef>,
    /// Area effects of boss mechanics per encounter (bundled, each overridable per encounter).
    pub boss_effects: Vec<BossEffects>,
    /// Arena frames per encounter (bundled, each overridable per encounter).
    pub arena_frames: Vec<ArenaFrame>,
    /// Override files that were present but unusable; the bundled list was used instead.
    pub warnings: Vec<String>,
}

impl Curated {
    pub fn bundled() -> Self {
        Self::load(None)
    }

    pub fn load(override_dir: Option<&Path>) -> Self {
        let mut warnings = Vec::new();
        let consumables = load_list(
            override_dir,
            CONSUMABLES_FILE,
            include_str!("../data/consumables.json"),
            &mut warnings,
        );
        let cooldowns = load_list(
            override_dir,
            MAJOR_CDS_FILE,
            include_str!("../data/major_cds.json"),
            &mut warnings,
        );
        let defensives = load_list(
            override_dir,
            DEFENSIVES_FILE,
            include_str!("../data/personal_defensives.json"),
            &mut warnings,
        );
        let procs = load_list(
            override_dir,
            PROCS_FILE,
            include_str!("../data/procs.json"),
            &mut warnings,
        );
        let player_cooldowns = load_list(
            override_dir,
            PLAYER_COOLDOWNS_FILE,
            include_str!("../data/player_cooldowns.json"),
            &mut warnings,
        );
        let raid_frame_auras = load_list(
            override_dir,
            RAID_FRAME_AURAS_FILE,
            include_str!("../data/raid_frame_auras.json"),
            &mut warnings,
        );
        let enemy_debuffs = load_list(
            override_dir,
            ENEMY_DEBUFFS_FILE,
            include_str!("../data/enemy_debuffs.json"),
            &mut warnings,
        );
        let lockout_debuffs = load_list(
            override_dir,
            LOCKOUT_DEBUFFS_FILE,
            include_str!("../data/lockout_debuffs.json"),
            &mut warnings,
        );
        let phase_names = load_list(
            override_dir,
            PHASE_NAMES_FILE,
            include_str!("../data/phase_names.json"),
            &mut warnings,
        );
        let phases = load_phase_configs(override_dir, &mut warnings);
        let effects = drawable_effects(
            load_list::<EffectList>(
                override_dir,
                RAID_EFFECTS_FILE,
                include_str!("../data/raid_effects.json"),
                &mut warnings,
            )
            .effects,
            &list_label(override_dir, RAID_EFFECTS_FILE),
            &mut warnings,
        );
        let boss_effects = load_boss_effects(override_dir, BUNDLED_BOSS_EFFECTS, &mut warnings);
        let arena_frames = load_arena_frames(override_dir, BUNDLED_ARENA_FRAMES, &mut warnings);
        Self {
            consumables,
            cooldowns,
            defensives,
            procs,
            player_cooldowns,
            raid_frame_auras,
            enemy_debuffs,
            lockout_debuffs,
            phase_names,
            phases,
            effects,
            boss_effects,
            arena_frames,
            warnings,
        }
    }

    /// The raid effects followed by the encounter's boss effects.
    pub fn effects_for(&self, encounter_id: u32) -> impl Iterator<Item = &EffectDef> {
        let boss = self
            .boss_effects
            .iter()
            .filter(move |b| b.encounter_id == encounter_id)
            .flat_map(|b| &b.effects);
        self.effects.iter().chain(boss)
    }

    pub fn arena_frame(&self, encounter_id: u32) -> Option<&ArenaFrame> {
        self.arena_frames
            .iter()
            .find(|frame| frame.encounter_id == encounter_id)
    }

    /// Display priority of a curated raid frame aura (lower first); `None` if it is not listed.
    pub fn raid_frame_priority(&self, spell_id: u32) -> Option<u8> {
        self.raid_frame_auras
            .include
            .iter()
            .find(|aura| aura.spell_id == spell_id)
            .map(|aura| aura.priority)
    }

    pub fn raid_frame_excluded(&self, spell_id: u32) -> bool {
        self.raid_frame_auras.exclude.contains(&spell_id)
    }

    pub fn enemy_debuff_kind(&self, spell_id: u32) -> Option<EnemyDebuffKind> {
        self.enemy_debuffs
            .debuffs
            .iter()
            .find(|debuff| debuff.spell_id == spell_id)
            .map(|debuff| debuff.kind)
    }

    pub fn is_lockout(&self, spell_id: u32) -> bool {
        self.lockout_debuffs
            .debuffs
            .iter()
            .any(|debuff| debuff.spell_id == spell_id)
    }

    /// The user's phase config for an encounter, if any.
    pub fn phase_config(&self, encounter_id: u32) -> Option<&PhaseConfig> {
        self.phases.iter().find(|c| c.encounter_id == encounter_id)
    }

    /// The curated name of the encounter's auto-detected intermissions, if any.
    pub fn intermission_name(&self, encounter_id: u32) -> Option<&str> {
        self.phase_names
            .encounters
            .iter()
            .find(|names| names.encounter_id == encounter_id)
            .and_then(|names| names.intermission.as_deref())
    }

    pub fn consumable_kind(&self, spell_id: u32, spell_name: &str) -> Option<ConsumableKind> {
        let list = &self.consumables;
        list.consumables
            .iter()
            .find(|item| item.spell_id == spell_id)
            .map(|item| item.kind)
            .or_else(|| {
                list.name_patterns
                    .iter()
                    .find(|pattern| spell_name.contains(&pattern.contains))
                    .map(|pattern| pattern.kind)
            })
    }

    /// The cooldown entry for `spell_id` cast by a player of `spec_id`. An entry for the
    /// caster's spec wins over a class-wide one; entries of other classes never match.
    pub fn cooldown(&self, spell_id: u32, spec_id: Option<u32>) -> Option<&CooldownSpell> {
        let class_id = spec_id.and_then(spec).map(|spec| spec.class_id);
        let mut class_wide = None;
        for entry in self
            .cooldowns
            .cooldowns
            .iter()
            .filter(|entry| entry.spell_id == spell_id)
        {
            if spec_id.is_some_and(|id| entry.specs.contains(&id)) {
                return Some(entry);
            }
            if entry.specs.is_empty() && class_id.is_none_or(|id| id == entry.class_id) {
                class_wide = class_wide.or(Some(entry));
            }
        }
        class_wide
    }

    /// The cooldown entry named `name` for a player of `spec_id`: a cooldown's buff often has
    /// another ID than its cast (Arcane Surge casts as 365350 and buffs as 365362).
    pub fn cooldown_named(&self, name: &str, spec_id: Option<u32>) -> Option<&CooldownSpell> {
        self.cooldowns
            .cooldowns
            .iter()
            .filter(|entry| entry.name == name)
            .find_map(|entry| self.cooldown(entry.spell_id, spec_id))
    }

    /// Whether the player-page catalogue has rotation entries for `spec_id`; specs without any
    /// (also those with only a shield, proc or utility entry) get the fallback rows (most-cast
    /// spells as rotation).
    pub fn has_rotation_entries(&self, spec_id: u32) -> bool {
        spec(spec_id).is_some_and(|spec| {
            self.player_cooldowns.spells.iter().any(|entry| {
                entry.kind == PlayerCooldownKind::Rotation
                    && entry.class_id == spec.class_id
                    && (entry.specs.is_empty() || entry.specs.contains(&spec_id))
            })
        })
    }

    /// The player-page catalogue entry for `spell_id` cast or worn by a player of `spec_id`.
    pub fn player_cooldown(&self, spell_id: u32, spec_id: u32) -> Option<&PlayerCooldown> {
        let class_id = spec(spec_id)?.class_id;
        self.player_cooldowns.spells.iter().find(|entry| {
            entry.spell_id == spell_id
                && entry.class_id == class_id
                && (entry.specs.is_empty() || entry.specs.contains(&spec_id))
        })
    }

    pub fn defensives_for(&self, spec_id: u32) -> Vec<&PersonalDefensive> {
        let Some(class_id) = spec(spec_id).map(|spec| spec.class_id) else {
            return Vec::new();
        };
        self.defensives
            .defensives
            .iter()
            .filter(|def| {
                def.class_id == class_id && (def.specs.is_empty() || def.specs.contains(&spec_id))
            })
            .collect()
    }

    /// A cast that is a proc or passive trigger, not a player action.
    pub fn is_proc(&self, spell_id: u32) -> bool {
        self.procs.procs.iter().any(|p| p.spell_id == spell_id)
    }

    pub fn defensive(&self, spell_id: u32, spec_id: u32) -> Option<&PersonalDefensive> {
        self.defensives_for(spec_id)
            .into_iter()
            .find(|def| def.spell_id == spell_id)
    }

    /// Whether a personal defensive of any class or spec is an absorb shield.
    pub fn is_shield(&self, spell_id: u32) -> bool {
        self.defensives
            .defensives
            .iter()
            .any(|def| def.spell_id == spell_id && def.shield)
    }
}

/// The override file's path when there is one, else the bundled file's name.
fn list_label(override_dir: Option<&Path>, file: &str) -> String {
    override_dir
        .map(|dir| dir.join(file))
        .filter(|path| path.is_file())
        .map_or_else(|| file.to_owned(), |path| path.display().to_string())
}

fn load_list<T: DeserializeOwned>(
    override_dir: Option<&Path>,
    file: &str,
    bundled: &str,
    warnings: &mut Vec<String>,
) -> T {
    if let Some(dir) = override_dir {
        let path = dir.join(file);
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(list) => return list,
                Err(err) => warnings.push(format!(
                    "{} is invalid and was ignored: {err}",
                    path.display()
                )),
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => warnings.push(format!(
                "{} could not be read and was ignored: {err}",
                path.display()
            )),
        }
    }
    serde_json::from_str(bundled).expect("bundled curated list is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boss_effects_json(encounter_id: u32, name: &str) -> String {
        format!(
            r#"{{ "version": 1, "encounter_id": {encounter_id}, "effects": [
                {{ "spell_ids": [7], "name": "{name}", "trigger": "cast", "anchor": "target_at_cast",
                   "radius_yd": 3.5, "duration": {{ "type": "fixed", "ms": 2000 }},
                   "evidence": {{ "aura_ids": [], "hit_ids": [8] }},
                   "kind": "harmful", "category": "boss_mechanic" }} ] }}"#
        )
    }

    fn names(lists: &[BossEffects]) -> Vec<(u32, &str)> {
        lists
            .iter()
            .flat_map(|b| b.effects.iter().map(|e| (b.encounter_id, e.name.as_str())))
            .collect()
    }

    #[test]
    fn boss_effects_override_replaces_the_bundled_encounter() {
        let bundled = [
            boss_effects_json(3455, "Bundled Froth"),
            boss_effects_json(3421, "Bundled Breaker"),
        ];
        let bundled: Vec<&str> = bundled.iter().map(String::as_str).collect();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(BOSS_EFFECTS_DIR);
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join("froth.json"),
            boss_effects_json(3455, "My Froth"),
        )
        .unwrap();

        let mut warnings = Vec::new();
        let lists = load_boss_effects(Some(dir.path()), &bundled, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            names(&lists),
            [(3421, "Bundled Breaker"), (3455, "My Froth")]
        );
        assert_eq!(
            names(&load_boss_effects(None, &bundled, &mut warnings)),
            [(3455, "Bundled Froth"), (3421, "Bundled Breaker")]
        );
    }
}
