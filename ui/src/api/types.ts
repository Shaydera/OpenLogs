/** Mirrors the DTOs of `crates/openlogs-service` (serde camelCase). Times are zone-less log wall-clock values sent as Unix ms. */
/** `ended`: a combat pull that went quiet without a kill or a wipe. */
export type Outcome = 'kill' | 'wipe' | 'incomplete' | 'ended';
export type Role = 'tank' | 'healer' | 'damage';

/** Bosses of the dungeon killed in a run (mirrors `BossProgressDto`). */
export interface BossProgress {
  killed: number;
  total: number;
}

/** The game a log comes from (mirrors `GameDto`). */
/** The games with game data of their own; every other game reads retail's. */
export type DataGame = 'retail' | 'forever';

export type Game = { kind: 'retail' } | { kind: 'classicEra' } | { kind: 'forever' } | { kind: 'other'; projectId: number };

/** A completed key against its time limits (mirrors `TimerDto`). */
export type KeyTimer = { kind: 'inTime'; upgrades: number } | { kind: 'overTime' };

/** A whole run (mirrors `RunDto`): a Mythic+ key or a dungeon visit. */
export interface RunInfo {
  /** Set for a Mythic+ run. */
  key: KeyInfo | null;
  instanceId: number;
  /** Bosses with a killed boss pull in the run, each counted once. */
  killedBosses: number;
  /** The log is still being written inside the run, so the row changes as it grows. */
  running: boolean;
  /** A later line may still change the row: the run is running, or was left and a later visit may continue it. */
  provisional: boolean;
}

/** Mythic+ details of a run row (mirrors `KeyDto`). */
export interface KeyInfo {
  challengeModeId: number;
  keystoneLevel: number;
  /** Affix IDs as logged; shown raw until curated names exist. */
  affixIds: number[];
  /** Time from `CHALLENGE_MODE_END`; `null` without an end. */
  totalTimeMs: number | null;
  /** Bosses killed of the dungeon's boss list; `null` without dungeon data for the key. */
  bosses: BossProgress | null;
  /** Only when the dungeon data shows the run completed and the log has its time. */
  timer: KeyTimer | null;
}

/** A fight outside boss encounters, found from the combat itself (mirrors `CombatDto`). */
export interface CombatInfo {
  /** Enemies fought, the one the row is named after included. */
  enemyCount: number;
}

/** A boss pull, a combat pull when `combat` is set, or a whole run when `run` is set; all open by `index`. */
export interface FightRow {
  index: number;
  encounterId: number;
  name: string;
  difficulty: number;
  /** `null` for unknown difficulty IDs, which the UI shows raw. */
  difficultyLabel: string | null;
  outcome: Outcome;
  durationMs: number;
  bossHpPercent: number | null;
  playerCount: number;
  startUnixMs: number;
  zone: string | null;
  /** Set when this row is a whole run; its pulls are rows of their own. */
  run: RunInfo | null;
  /** Log index of the run this boss or combat pull belongs to. */
  runIndex: number | null;
  combat: CombatInfo | null;
}

export interface LogView {
  /** Identifies the log across sessions: its file name. */
  id: string;
  fileName: string;
  sizeBytes: number;
  cacheHit: boolean;
  logVersion: number | null;
  build: string | null;
  /** `null` for logs whose header names no project. */
  game: Game | null;
  /** The game data the log's game reads. */
  dataGame: DataGame;
  advancedLogging: boolean;
  brokenLines: number;
  /** Unreadable lines by event name; lines without a readable name count only in `brokenLines`. */
  brokenByEvent: Record<string, number>;
  warnings: string[];
  zone: string | null;
  startUnixMs: number | null;
  fights: FightRow[];
}

export interface RecentLog {
  id: string;
  fileName: string;
  sizeBytes: number;
  zone: string | null;
  startUnixMs: number | null;
  pullCount: number;
  openedAtUnixMs: number;
  /** False when the browser cannot open the log again without the user choosing its file. */
  exists: boolean;
}

export type ConsumableKind = 'combat_potion' | 'health_potion' | 'healthstone' | 'mana_potion';
export type CooldownCategory = 'offensive' | 'raid_defensive' | 'bloodlust';

export interface Kpis {
  players: number;
  durationMs: number;
  raidDamage: number;
  raidDps: number;
  deaths: number;
  firstDeathMs: number | null;
  combatPotions: number;
  playersWithoutCombatPotion: number;
  healthstones: number;
  healthPotions: number;
}

export interface Phase {
  /** `trash`: time between the boss pulls of a run. */
  kind: 'boss' | 'intermission' | 'trash';
  number: number;
  startMs: number;
  endMs: number;
  /** From a phase config or a run's boss; `null` for detected phases and trash. */
  name: string | null;
}

export interface TimelineMarkers {
  deaths: { t: number; player: number }[];
  bloodlust: { t: number; player: number; spellId: number }[];
  bossCasts: { t: number; spellId: number }[];
}

export interface OverviewTimeline {
  /** The whole pull, whatever the range. */
  durationMs: number;
  /** The time of the filter's cut death; `null` without a cutoff or when the pull did not reach it. */
  cutoffMs: number | null;
  /** Whole-pull markers. */
  markers: TimelineMarkers;
  bossHpStepMs: number;
  /** Boss HP percent per step; `null` where the boss reported nothing (intermissions). */
  bossHp: (number | null)[];
  dpsStepMs: number;
  raidDps: number[];
  phases: Phase[];
}

export interface PlayerRef {
  actorId: number;
  name: string;
  specId: number | null;
  /** E.g. "Arcane Mage"; `null` without a known spec. */
  specName: string | null;
  /** Icon name of the spec; `null` without a known spec. */
  specIcon: string | null;
  classId: number | null;
  classToken: string | null;
  role: Role | null;
}

export interface Hit {
  t: number;
  /** 0 = melee. */
  spellId: number;
  sourceName: string | null;
  amount: number;
  overkill: number;
  /** Falling, lava, drowning and other world damage. */
  environmental: boolean;
  /** A damage-over-time tick: a source-less one is a debuff whose caster is gone ("Debuff"). */
  periodic: boolean;
}

/** A death-context entry: a personal defensive, the healthstone, the health potion, or the combat potion while its cooldown runs. */
export type ContextItem = 'healthstone' | 'health_potion' | 'combat_potion' | 'defensive';
/** `never_used`: a defensive not used once before the death although it would have been ready again. */
export type ContextState = 'used' | 'on_cooldown' | 'available' | 'never_used';

export interface ContextEntry {
  item: ContextItem;
  /** The stone or potion used, else the item's representative spell; the defensive's spell. */
  spellId: number;
  state: ContextState;
  /** Time of the use for `used` and `on_cooldown`. */
  t: number | null;
}

export interface DeathEntry {
  player: number;
  playerName: string;
  /** Milliseconds since the pull started. */
  t: number;
  killingBlow: Hit | null;
  damageLast5s: { spellId: number; amount: number; environmental: boolean }[];
  damageTaken5s: number;
  healingTaken5s: number;
  hpBeforePct: number | null;
  resurrectedAt: number | null;
  context: ContextEntry[];
}

export interface ConsumableEntry {
  player: number;
  t: number;
  spellId: number;
  kind: ConsumableKind;
}

export interface CooldownEntry {
  player: number;
  t: number;
  spellId: number;
  category: CooldownCategory;
  durationMs: number;
}

/** Mirrors `crates/openlogs-service/src/overview_dto.rs`. */
export interface QuickOverview {
  kpis: Kpis;
  timeline: OverviewTimeline;
  players: PlayerRef[];
  /** Spell names by ID (JSON object keys are strings). */
  spells: Record<string, { name: string }>;
  deaths: DeathEntry[];
  consumables: ConsumableEntry[];
  cooldowns: CooldownEntry[];
}

/** Mirrors `crates/openlogs-service/src/compare_dto.rs`. */
export interface PlayerSide {
  /** The player's actor in that pull; ids differ between pulls. */
  actorId: number;
  dps: number;
  hps: number;
  deaths: number;
}

export interface ComparedPlayer {
  /** Name, class, spec and role; its `actorId` belongs to the pull that named the player. */
  player: PlayerRef;
  /** `null` when the player was not in that pull. */
  a: PlayerSide | null;
  b: PlayerSide | null;
  /** DPS in B minus DPS in A; `null` unless the player was in both pulls. */
  dpsDelta: number | null;
}

export interface PullSide {
  fightIndex: number;
  /** The whole pull. */
  overview: QuickOverview;
}

export interface PullComparison {
  /** The earlier pull. */
  a: PullSide;
  /** The later pull. */
  b: PullSide;
  /** Players of both pulls by |DPS difference|, then players of one pull by DPS. */
  players: ComparedPlayer[];
}

export type PullSetKind = 'all' | 'wipes' | 'kills';
export interface PullSet {
  kind: PullSetKind;
  encounterId: number;
  difficulty: number;
  fights: number[];
}
export type SetCommand =
  | { command: 'quick_overview'; args: { filter: ReportFilter | null } }
  | { command: 'damage_done_report' | 'healing_report' | 'damage_taken_report'; args: { filter: ReportFilter } }
  | { command: 'deaths_report'; args: { filter: ReportFilter; scope: Scope } }
  | { command: 'casts_report'; args: { filter: ReportFilter; scope: Scope; group: Dimension; hideProcs: boolean } }
  | { command: 'auras_report'; args: { filter: ReportFilter; scope: Scope; kind: AuraKind; group: Dimension } }
  | { command: 'interrupts_report'; args: { filter: ReportFilter; scope: Scope; group: Dimension } }
  | { command: 'breakdown_report'; args: { filter: ReportFilter; scope: Scope; metric: ScopeMetric; group: Dimension } }
  | { command: 'filter_options'; args: { filter: ReportFilter; scope: Scope; metric: ScopeMetric; dimension: Dimension } };
export interface SetPull {
  fightIndex: number;
  /** `durationMs` is the analysed part of the pull, up to its cut. */
  kpis: Kpis;
  /** The pull's own cut death; `null` when it did not reach the cutoff. */
  cutoffMs: number | null;
  pullDurationMs: number;
  bossHpStepMs: number;
  bossHp: (number | null)[];
}
export interface SetOverview {
  overview: QuickOverview;
  pulls: SetPull[];
}

export interface SetDeathsPull {
  fightIndex: number;
  durationMs: number;
  deaths: DeathRecap[];
  kills: Kill[];
  lifetime: { player: number; firstDeathMs: number | null }[];
}
export interface KillingBlowRow {
  spellId: number;
  environmental: boolean;
  sources: string[];
  count: number;
}
export interface PlayerDeaths {
  player: number;
  pulls: number;
  deaths: number;
}
/** A set's deaths report: `deaths` and `kills` stay empty, the pulls carry them. */
export interface SetDeaths extends DeathsReport {
  pulls: SetDeathsPull[];
  byKillingBlow: KillingBlowRow[];
  noLethal: number;
  byPlayer: PlayerDeaths[];
}
export interface SetKicksPull {
  fightIndex: number;
  durationMs: number;
  interrupts: InterruptsReport['interrupts'];
  dispels: InterruptsReport['dispels'];
  missed: InterruptsReport['missed'];
}
export interface SetInterrupts extends InterruptsReport {
  pulls: SetKicksPull[];
}
/** Where one pull starts and ends on a set's merged time axis. */
export interface Seam {
  fightIndex: number;
  startMs: number;
  endMs: number;
}
export interface SetAuras extends AurasReport {
  pulls: Seam[];
}
export const isSetReport = (data: object): data is SetDeaths | SetInterrupts | SetAuras => 'pulls' in data;
export interface SetProgress {
  done: number;
  total: number;
}

export type Attribution = 'augmented' | 'reattributed';

export interface ReportFilter {
  /** ms since the pull started; `null` = from the start / to the end. */
  startMs: number | null;
  endMs: number | null;
  attribution: Attribution;
  /** Damage counts the overkill of killing hits. */
  includeOverkill: boolean;
  /** Every view ends at this player death, as if the pull ended there; `null` = the whole pull. */
  deathCutoff: number | null;
}

export type Side = 'friendly' | 'enemy';
export type UnitRef =
  | { kind: 'player'; actorId: number }
  | { kind: 'pet'; owner: number; name: string }
  | { kind: 'unit'; name: string }
  | { kind: 'instance'; actorId: number }
  | { kind: 'environment' };
export type AbilityRef = { kind: 'name'; name: string } | { kind: 'id'; spellId: number };
export interface Scope {
  perspective: Side;
  source: UnitRef[];
  target: UnitRef[];
  ability: AbilityRef[];
}
export type ScopeMetric = 'damageDone' | 'healing' | 'damageTaken' | 'casts' | 'interrupts' | 'buffs' | 'debuffs' | 'deaths' | 'resources';
export type Dimension = 'source' | 'ability' | 'target';
export type BreakdownRowKind = 'own' | 'support' | 'unmatched' | 'proc';
/** `pet`: the name of the pets that cast the ability, as logged; `null` for what players cast themselves. */
export type RowKey = { kind: 'unit'; unit: UnitRef } | { kind: 'ability'; ability: AbilityRef; rowKind: BreakdownRowKind; pet: string | null };
/** `name` is as logged and empty when the log has none; `number` numbers one instance among the units of its name. */
export interface BreakdownRow {
  key: RowKey;
  name: string;
  number: number | null;
  spellId: number;
  amount: number;
  share: number;
  /** The part of `amount` that went into or came from shields; 0 for Aug support rows. */
  absorbed: number;
  /** Healing: the part of `amount` heal absorbs took. */
  healAbsorbed: number;
  /** Heals: their overheal, and what they healed before Aug support moved. */
  overheal: number;
  healed: number;
  hits: number;
  crits: number;
  /** Ability rows: melee swings, and presses on top-level rows; 0 for unit rows. */
  casts: number;
  /** What the hits booked; Aug credit is no hit's. */
  hitAmount: number;
  /** The hits that were periodic ticks and what they booked; the rest were direct hits. */
  ticks: number;
  tickAmount: number;
  /** In type order; a hit a shield swallowed completely is a hit. */
  misses: MissCount[];
  /** Pet ability rows: the pets the amounts come from, what "Show only" selects as the source. */
  pets: UnitRef[];
}
export type MissType = 'absorb' | 'block' | 'deflect' | 'dodge' | 'evade' | 'immune' | 'miss' | 'parry' | 'reflect' | 'resist' | 'other';
export interface MissCount {
  type: MissType;
  count: number;
}
export interface GroupedRow extends BreakdownRow {
  perSecond: number;
  splits: { dimension: Dimension; rows: BreakdownRow[] }[];
}
export interface Breakdown {
  group: Dimension;
  side: Dimension[];
  total: number;
  durationMs: number;
  perSecond: number;
  rows: GroupedRow[];
  roster: PlayerRef[];
}
export interface FilterOption {
  value: { kind: 'unit'; unit: UnitRef } | { kind: 'ability'; ability: AbilityRef };
  name: string;
  number: number | null;
  npcId: number | null;
  instances: { actorId: number; number: number }[];
  pets: string[];
  primarySpell: number | null;
  variants: { spellId: number; casts: number; hits: number; heals: number; auras: number }[];
}

/** `unmatched`: Reattributed support from hits no ability could be matched to. */
export type RowKind = 'own' | 'pet' | 'support_given' | 'unmatched';

export interface AbilityRow {
  spellId: number;
  actorId: number;
  /** Pet name for pet rows, the Evoker for support rows. */
  actorName: string;
  kind: RowKind;
  /** Reattributed mode: net of `support` (negative for the unmatched row). */
  amount: number;
  /** Reattributed mode: the part of the logged amount that moved to Evokers. */
  support: number;
  overheal: number;
  hits: number;
  crits: number;
  /** Largest single positive amount. */
  maxHit: number;
  /** Periodic hits (DoT/HoT ticks). */
  ticks: number;
}

export interface PlayerAmount {
  player: number;
  amount: number;
}

/** Whom an amount went to: an enemy (or friendly NPC) by name, a player of the roster, or an unnamed unit. */
export interface TargetRef {
  kind: 'unit' | 'player' | 'unknown';
  /** The unit's name; empty for players and unknown units. */
  name: string;
  player: number | null;
  /** Units of this name that took damage in the range; 0 when not counted. */
  units: number;
}

export interface TargetShare {
  target: TargetRef;
  /** Net of Aug support in Reattributed mode. */
  amount: number;
  /** The part of `amount` that went into or came from shields. */
  absorbed: number;
  /** Healing: the part of `amount` heal absorbs took. */
  healAbsorbed: number;
  hits: number;
  crits: number;
}

/** A player's largest abilities on one colour group (`group`: its enemy name, `null` for "Other"). */
export interface GroupAbilities {
  group: string | null;
  abilities: { spellId: number; amount: number }[];
}

/** Support of one Evoker's buff ("Ebon Might · Speronis"). */
export interface BuffShare {
  buffId: number;
  evoker: number;
  amount: number;
}

interface ReportBase {
  durationMs: number;
  total: number;
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

export interface PlayerDamage {
  player: number;
  own: number;
  supportReceived: number;
  supportGiven: number;
  /** The Evoker's share inside their own events; counted in both modes. */
  supportSelf: number;
  total: number;
  perSecond: number;
  share: number;
  abilities: AbilityRow[];
  supportByRecipient: PlayerAmount[];
  supportReceivedFrom: PlayerAmount[];
  supportReceivedByBuff: BuffShare[];
  /** What the player's buffs added (own share included), by buff. */
  supportCreditedByBuff: BuffShare[];
  targets: TargetShare[];
  groupAbilities: GroupAbilities[];
}

export interface DamageReport extends ReportBase {
  players: PlayerDamage[];
  /** The raid's largest enemy groups in the range, largest first: the bars' colours. */
  colorGroups: string[];
}

export interface PlayerHealing {
  player: number;
  healing: number;
  absorbs: number;
  overheal: number;
  supportReceived: number;
  supportGiven: number;
  /** The Evoker's share inside their own events; counted in both modes. */
  supportSelf: number;
  total: number;
  perSecond: number;
  share: number;
  abilities: AbilityRow[];
  supportByRecipient: PlayerAmount[];
  /** Support received, by Evoker. */
  supportReceivedFrom: PlayerAmount[];
  supportReceivedByBuff: BuffShare[];
  /** What the player's buffs added (own share included), by buff. */
  supportCreditedByBuff: BuffShare[];
  targets: TargetShare[];
}

export interface HealingReport extends ReportBase {
  overheal: number;
  players: PlayerHealing[];
}

/** A spell in a damage-taken summary; world damage is kept apart from melee (both spell 0). */
export interface TakenSpell extends SpellAmount {
  environmental: boolean;
}

export interface TakenAbility {
  spellId: number;
  /** World damage, kept apart from melee (both spell 0). */
  environmental: boolean;
  sourceName: string | null;
  /** The source when it is a player (in the roster); `null` for NPCs, world and source-less damage. */
  sourceId: number | null;
  amount: number;
  absorbed: number;
  hits: number;
  playersHit: number;
}

export interface TakenPlayer {
  player: number;
  amount: number;
  absorbed: number;
  perSecond: number;
  share: number;
  /** The player's damage taken by spell and source, largest first (`playersHit` is 1). */
  abilities: TakenAbility[];
}

export interface DamageTakenReport extends ReportBase {
  byAbility: TakenAbility[];
  byPlayer: TakenPlayer[];
}

export type Metric = 'damage' | 'healing';

/** A buff row's kind; also its colour on the player page. */
export type BuffKind = 'aug' | 'lust' | 'external' | 'cooldown' | 'proc' | 'shield' | 'defensive';

/** A cast row's group: major cooldown, rotation (curated, or the most-cast spells of a spec without curated rows) or defensive. */
export type CastKind = 'major' | 'rotation' | 'defensive';

export interface PlayerDeath {
  t: number;
  resurrectedAt: number | null;
  killingBlow: Hit | null;
  /** The res spell; `source` is the caster when it is a player in `roster`. */
  resurrectedBy: { spellId: number; source: number | null } | null;
  /** The killing blow's spell hitting in a row before the death. */
  lethalBurst: { spellId: number; count: number; windowMs: number } | null;
  /** Defensives and consumables at the moment of death (as on the Overview). */
  context: ContextEntry[];
}

export interface PlayerAbility extends AbilityRow {
  /** The player's own casts of a spell of this name; `null` without casts and for pet and support rows. */
  casts: number | null;
  /** Created by an Evoker's buff and also logged as support (Fate Mirror, Breath of Eons). */
  aug: boolean;
  /** Pet names merged into the pet row; 0 for other rows. */
  pets: number;
  /** Reattributed mode: the row's `support` by buff and Evoker. */
  supportFrom: BuffShare[];
  /** Reattributed mode, an Evoker's support rows: the players the buff supported. */
  recipients: SupportRecipient[];
  /** The row by target, largest first. */
  targets: TargetShare[];
}

export interface SupportRecipient {
  player: number;
  amount: number;
  abilities: SupportedAbility[];
}

export interface SupportedAbility {
  /** `null` for hits no ability could be matched to. */
  spellId: number | null;
  /** The pet's name when a pet cast it. */
  petName: string | null;
  amount: number;
}

export interface SpellAmount {
  spellId: number;
  amount: number;
}

export interface PlayerDetail {
  player: PlayerRef;
  specName: string | null;
  itemLevel: number | null;
  maxHp: number | null;
  metric: Metric;
  /** The Aug mode this page was computed with. */
  attribution: Attribution;
  /** The range clipped to the pull. */
  startMs: number;
  endMs: number;
  total: number;
  otherModeTotal: number;
  perSecond: number;
  /** 1-based; 0 = not ranked. */
  rank: number;
  rankedPlayers: number;
  supportReceived: number;
  supportReceivedFrom: PlayerAmount[];
  /** Whom the player damaged or healed, largest first. */
  targets: TargetShare[];
  /** The raid's largest enemy groups in the range (damage only): the bars' colours. */
  colorGroups: string[];
  healingReceived: number;
  deaths: PlayerDeath[];
  consumables: { t: number; spellId: number; kind: ConsumableKind }[];
  abilities: PlayerAbility[];
  /** The pet row's parts: every pet ability by pet name, largest first (the expanded pet row). */
  petAbilities: PlayerAbility[];
  takenBySpell: TakenSpell[];
  seriesStepMs: number;
  series: number[];
  castRows: { spellId: number; kind: CastKind; durationMs: number; times: number[]; link: AbilityLink | null }[];
  /** The player's own casts, most frequent spells first (at most 12). */
  castTimeline: { spellId: number; kind: CastKind; durationMs: number; times: number[]; link: AbilityLink | null }[];
  buffRows: { spellId: number; source: number; kind: BuffKind; intervals: [number, number][]; uptime: number }[];
  /** Ebon Might on the player from any Evoker, merged and clipped to the range. */
  ebonMight: [number, number][];
  /** Dead phases overlapping the range, clipped to it. */
  dead: [number, number][];
  /** The death time when the player was already dead at the range start. */
  deadSince: number | null;
  /** Evokers only: support and buff uptime per buffed player. */
  augmentation: AugTarget[];
  /** Mana percent per series step; empty without mana data. */
  mana: (number | null)[];
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

export type Detail =
  /** `spellName`: pinned once the page loaded, so the breadcrumb keeps it while other pages sit above. */
  | { kind: 'ability'; player: number; spellId: number; pet: string | null; spellName?: string }
  | { kind: 'target'; name: string };

export interface AugTarget {
  player: number;
  support: number;
  ebonMightUptime: number;
  prescienceUptime: number;
}

export interface AbilityHit {
  t: number;
  target: number;
  amount: number;
  critical: boolean;
  periodic: boolean;
}

export interface AbilityDetail {
  player: PlayerRef;
  spellId: number;
  spellName: string;
  /** Spell school bit mask. */
  school: number;
  pet: string | null;
  metric: Metric;
  startMs: number;
  endMs: number;
  total: number;
  playerTotal: number;
  casts: number[];
  hits: AbilityHit[];
  byTarget: { name: string; hits: number; crits: number; amount: number }[];
  median: number;
  uptime: number | null;
  dead: [number, number][];
  /** Unit names by actor id (JSON keys are strings). */
  targetNames: Record<string, string>;
  /** The shown name of each player in `targetNames`; other units are shown as logged. */
  shownNames: Record<string, string>;
}

export interface UnitLife {
  actor: number;
  firstHit: number;
  lastHit: number;
  death: number | null;
}

export interface TargetDetail {
  name: string;
  startMs: number;
  endMs: number;
  damageTaken: number;
  raidDamage: number;
  maxHp: number | null;
  isBoss: boolean;
  sharesBossHp: boolean;
  /** The encounter's main boss: its portrait belongs here. */
  primary: boolean;
  units: UnitLife[];
  waves: { startMs: number; units: number; killed: number; clearMs: number; avgLifeMs: number | null }[];
  byPlayer: PlayerAmount[];
  enemies: { name: string; units: number; damageTaken: number; isBoss: boolean; sharesBossHp: boolean; primary: boolean }[];
  roster: PlayerRef[];
}

export type RecapKind = 'damage' | 'heal' | 'absorb';

export interface RecapEvent {
  t: number;
  spellId: number;
  sourceName: string | null;
  kind: RecapKind;
  /** Damage incl. shielded part, effective heal, or absorbed amount. */
  amount: number;
  /** Damage only: the shielded part. */
  absorbed: number;
  /** Overkill (damage) or overheal (heals). */
  excess: number;
  hpPct: number | null;
  /** Falling, lava, drowning and other world damage (spell 0, like melee). */
  environmental: boolean;
  /** A damage or heal over time tick. */
  periodic: boolean;
  /** The player behind a pet, guardian or totem source ("Mulgar (Totem)"). */
  sourceOwnerName: string | null;
}

export interface DeathRecap extends DeathEntry {
  /** 1-based number of the death in the pull. */
  number: number;
  /** "Arcane Mage"; `null` without COMBATANT_INFO. */
  specName: string | null;
  /** The res spell; `source` is the caster when it is a player in `roster`. */
  resurrectedBy: PlayerDeath['resurrectedBy'];
  /** The killing blow's spell hitting in a row before the death. */
  lethalBurst: PlayerDeath['lethalBurst'];
  maxHp: number | null;
  /** The last full-HP sample of the life, else the life's start. */
  windowStartMs: number;
  windowFromFullHp: boolean;
  /** The last 8 s, oldest first. */
  events: RecapEvent[];
  hp: { t: number; pct: number }[];
  buffs: { spellId: number; sourceName: string | null }[];
}

/** An enemy's death. */
export interface Kill {
  t: number;
  /** The unit with its number among the units of its name. */
  unit: ReportUnit;
  killingBlow: Hit | null;
  /** Who landed the killing blow; a pet's is its owner's. */
  killer: ReportUnit | null;
  aliveMs: number | null;
}

export interface DeathsReport {
  /** Friendlies: player deaths with their recap. */
  deaths: DeathRecap[];
  /** Enemies: kills. */
  kills: Kill[];
  /** The killing spell that killed most often; the earlier on a tie. */
  mostLethal: { spellId: number; environmental: boolean; count: number } | null;
  /** Deaths a resurrect ended. */
  rezzed: number;
  /** Units that died at least once. */
  deadUnits: number;
  /** Time dead inside the range over the listed deaths. */
  deadMs: number;
  /** Enemies: the unit with the most killing blows. */
  topKiller: { unit: ReportUnit; count: number } | null;
  avgAliveMs: number | null;
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

/** One player's row of one ability, with what the breakdown does not carry. */
export interface CastExtra {
  player: number;
  ability: AbilityRef;
  procTrigger: boolean;
  /** The row's cast ID with the most casts. */
  spellId: number;
  casts: number;
  /** The first cast in the range (ms from the pull); equal counts are ordered by it. */
  firstCastMs: number;
  uptime: number | null;
  /** The ability page with this spell's hits; `null` when it has none. */
  link: AbilityLink | null;
}

/** Where a cast spell's hits are: cast and hit IDs often differ. */
export interface AbilityLink {
  spellId: number;
  metric: Metric;
}

export interface CastsReport {
  breakdown: Breakdown;
  /** One per player and ability row in scope. */
  extras: CastExtra[];
}

export type AuraKind = 'buffs' | 'debuffs';

/** Who has an aura: a player (in `roster`), or every enemy of one name. */
export interface AuraHolder {
  name: string;
  player: number | null;
}

/** One aura on one holder. */
export interface AuraLane {
  holder: AuraHolder;
  spellId: number;
  spellIds: number[];
  /** The players who applied it (in `roster`), most applications first. */
  sources: number[];
  applications: number;
  uptime: number;
  intervals: [number, number][];
}

/** One aura (by aura: a lane per holder) or one holder (by target: a lane per aura). */
export interface AuraRow {
  key: RowKey;
  name: string;
  /** By aura: the aura and every spell ID of its name, `spellId` first; 0 and empty by target. */
  spellId: number;
  spellIds: number[];
  holder: AuraHolder | null;
  sources: number[];
  applications: number;
  /** Mean uptime over the lanes. */
  uptime: number;
  lanes: AuraLane[];
}

export interface AurasReport {
  group: Dimension;
  startMs: number;
  endMs: number;
  rows: AuraRow[];
  ebonMight: { uptime: number; allies: number } | null;
  /** Friendlies: players with an aura; enemies: players who applied one. */
  players: number;
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

/** A unit of a report list; `name` and `number` as for breakdown rows. */
export interface ReportUnit {
  unit: UnitRef;
  name: string;
  number: number | null;
}

/** The interrupts or the dispels of one unit or one stopped spell. */
export interface KickRow {
  key: RowKey;
  name: string;
  number: number | null;
  spellId: number;
  count: number;
}

export interface Interrupt {
  t: number;
  source: ReportUnit;
  spellId: number;
  target: ReportUnit;
  interruptedId: number;
}

export interface Dispel {
  t: number;
  source: ReportUnit;
  spellId: number;
  target: ReportUnit;
  removedId: number;
  stolen: boolean;
}

export interface InterruptsReport {
  group: Dimension;
  /** Most first; each lists only rows with at least one of its kind. */
  interruptRows: KickRow[];
  dispelRows: KickRow[];
  interrupts: Interrupt[];
  dispels: Dispel[];
  /** Friendlies only: casts of spells the raid interrupted at least once, completed without an interrupt. */
  missed: { t: number; source: ReportUnit; spellId: number }[];
  mostInterrupted: { spellId: number; count: number } | null;
  /** Units that interrupted and units that dispelled. */
  kickers: number;
  dispellers: number;
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

/** The power type of a unit's health track; its gains are the heals it received. */
export const HEALTH = -2;

export interface PowerTrack {
  powerType: number;
  series: (number | null)[];
  avgPct: number | null;
  minPct: number | null;
  cappedMs: number;
  gained: number;
  wasted: number;
  gains: { spellId: number; gained: number; wasted: number }[];
}

export interface ResourcesReport {
  startMs: number;
  endMs: number;
  stepMs: number;
  /** Players for friendlies, enemy units for enemies. */
  units: {
    unit: ReportUnit;
    /** One of the encounter's boss units. */
    boss: boolean;
    tracks: PowerTrack[];
    /** Dead phases in the range, clipped to it. */
    dead: [number, number][];
  }[];
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

/** The views of a report tab. */
export type ReportView = 'table' | 'timeline' | 'events';

/** The views' toggles and the Casts option they share with the table. */
export interface ViewOptions {
  beginCasts: boolean;
  rejected: boolean;
  hits: boolean;
  hideProcs: boolean;
}

export type EventsPageRequest = { kind: 'from'; offset: number; limit: number } | { kind: 'at'; t: number; limit: number };

/** A unit an event or a mark names: the logged unit itself, with the player a pet belongs to. */
export interface UnitInfo {
  actorId: number;
  name: string;
  number: number | null;
  owner: number | null;
  player: boolean;
}

export interface ActorSpell {
  actorId: number;
  spellId: number;
}

/** An Evoker's share of a hit, logged as its own support event. */
export interface SharePart {
  buffId: number;
  evoker: number;
  amount: number;
  /** Credited to the Evoker and named by the source or ability selection. */
  selected: boolean;
}

export type EventRowType =
  | 'damage'
  | 'tick'
  | 'melee'
  | 'ranged'
  | 'absorbed'
  | 'missed'
  | 'heal'
  | 'hotTick'
  | 'absorb'
  | 'beginCast'
  | 'cast'
  | 'interrupted'
  | 'rejected'
  | 'apply'
  | 'remove'
  | 'refresh'
  | 'stackGained'
  | 'stackLost'
  | 'died'
  | 'recap'
  | 'interrupt'
  | 'dispel'
  | 'steal';

export type CastOutcome = 'completed' | 'interrupted' | 'released' | 'noOutcome';

export type AuraType = 'buff' | 'debuff';

export interface EventRow {
  /** The logged line; a boss that dies at the pull's end counts on from the last one. */
  index: number;
  t: number;
  type: EventRowType;
  /** The log's event name. */
  event: string;
  source: number;
  spellId: number;
  target: number;
  /** The tab's figure as its table counts it. */
  amount: number | null;
  overkill: number;
  absorbed: number;
  blocked: number;
  resisted: number;
  overheal: number;
  critical: boolean;
  /** `[current, max]` of the target, when the logged unit HP is the target's. */
  targetHp: [number, number] | null;
  shares: SharePart[];
  /** Aura rows: the aura type the line logs. */
  auraKind: AuraType | null;
  stacks: number | null;
  /** Interrupts and dispels: the spell used; `spellId` is the one it stopped. */
  used: number | null;
  durationMs: number | null;
  stage: number | null;
  outcome: CastOutcome | null;
  reason: string | null;
  /** A follow-up cast: when its press was cast. */
  pressMs: number | null;
  by: ActorSpell | null;
  unknownBlow: boolean;
  environmental: boolean;
  missType: MissType | null;
  aliveMs: number | null;
  /** A recap row: the index of the death it leads up to. */
  contextOf: number | null;
}

export interface EventsPage {
  /** Rows in the range; context rows are not counted. */
  total: number;
  offset: number;
  rows: EventRow[];
  /** Dimensions narrowed to one value: never a column. */
  narrowed: Dimension[];
  /** Damage and healing: the scope's sum as the table counts it. */
  amount: number | null;
  unlistedSupport: number;
  hiddenProcs: number;
  units: UnitInfo[];
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}

export type TimelineItemKind =
  | 'instant'
  | 'channel'
  | 'castTime'
  | 'empowered'
  | 'interrupted'
  | 'noOutcome'
  | 'rejected'
  | 'aura'
  | 'hit'
  | 'death'
  | 'interrupt'
  | 'dispel'
  | 'steal';

export interface ItemAmount {
  rule: 'untilNextCast' | 'whileUp' | 'bossCast' | 'hit';
  amount: number;
  hits: number;
  targets: number;
  /** Aug support inside the amount. */
  support: number;
  healing: boolean;
}

export interface LogLine {
  t: number;
  event: string;
  spellId: number;
  stage?: number;
  reason?: string;
}

/** A channel as logged: the caster's aura of the cast's spell, applied or refreshed with the success. */
export interface Channel {
  /** The aura's removal, or its refresh by a recast; absent when the log has neither: it is drawn to its last tick, or stays at its press without one. */
  endMs?: number;
  /** Absent for a press of a channel spell whose own channel logged no hit: no ticks, no tail. */
  lastTickMs?: number;
  ticks: number[];
}

/** A mark of the timeline; absent parts are left out of the payload. */
export interface TimelineItem {
  kind: TimelineItemKind;
  startMs: number;
  endMs?: number;
  source: number;
  spellId: number;
  target: number;
  stage?: number;
  stacks?: number;
  used?: number;
  by?: ActorSpell;
  reason?: string;
  overkill?: number;
  rezzedMs?: number;
  aliveMs?: number;
  castStartMs?: number;
  amount?: ItemAmount;
  /** Where the drawing ends: the bar's end, or a channel's (an unclosed channel ends at its last tick); the start for a point. */
  spanEndMs: number;
  channel?: Channel;
  log?: LogLine[];
  /** Log lines not listed: beyond the first twelve, or every line of a wide window. */
  logMore?: number;
  track?: number;
}

/** A unit's power or health as logged: `[t, current, max]` samples. */
export interface PowerLine {
  powerType: number;
  samples: [number, number, number][];
}

export interface TimelineLane {
  /** `null`: the one lane of a view whose every dimension is narrowed. */
  key: RowKey | null;
  name: string;
  number: number | null;
  spellId: number;
  total: number;
  tracks: number;
  items: TimelineItem[];
  power: PowerLine[];
  dead: [number, number][];
  /** The lane's unit is one of the encounter's boss units. */
  boss: boolean;
}

export interface Timeline {
  /** The loaded window, clipped to the range. */
  startMs: number;
  endMs: number;
  axis: Dimension | null;
  lanes: TimelineLane[];
  context: TimelineItem[];
  legend: number[];
  units: UnitInfo[];
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
  linesListed: boolean;
  /** The widest window whose marks list their log lines. */
  listedWindowMs: number;
}

export type ReplayUnitKind = 'player' | 'pet' | 'boss' | 'add';

export interface ReplayUnit {
  actor: number;
  name: string;
  kind: ReplayUnitKind;
  specId: number | null;
  specIcon: string | null;
  classId: number | null;
  owner: number | null;
  /** Creature ID; `null` for players and pets. */
  npcId: number | null;
  /** The visible adds of one name are numbered from 1 in the order they were first positioned. */
  addNumber: number | null;
  /** An invisible helper that only casts for a boss; its position is where its effects start. */
  unseen: boolean;
}

/** A unit's positions as columns, sorted by `t`; the first sample may lie before the pull. */
export interface ReplayTrack {
  actor: number;
  t: number[];
  x: number[];
  y: number[];
  facing: number[];
  /** uiMapID of each sample. */
  map: number[];
}

/** World-coordinate extent of a UI map, as the log wrote it. */
export interface ReplayMapBounds {
  uiMapId: number;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
}

/** The curated square of the map a boss is fought in, centred on `x`/`y`. */
export interface ReplayArenaFrame {
  uiMapId: number;
  x: number;
  y: number;
  sizeYd: number;
}

export interface ReplayHealthTrack {
  actor: number;
  t: number[];
  current: number[];
  max: number[];
}

export interface ReplayPowerTrack {
  actor: number;
  powerType: number;
  t: number[];
  current: number[];
  max: number[];
}

export interface ReplayTargetTrack {
  actor: number;
  t: number[];
  target: number[];
}

export type ReplayCastOutcome = 'completed' | 'interrupted' | 'failed';

export interface ReplayCast {
  caster: number;
  spellId: number;
  target: number | null;
  startMs: number;
  /** Equals `startMs` for an instant cast. */
  endMs: number;
  outcome: ReplayCastOutcome;
}

export interface ReplayStackChange {
  t: number;
  stacks: number;
}

/** What an aura stands for in the replay; the unit frames filter by it. */
export type AuraCategory = 'encounter' | 'crowdControl' | 'amp' | 'cooldown' | 'other';

export interface ReplayAura {
  target: number;
  source: number;
  spellId: number;
  buff: boolean;
  startMs: number;
  endMs: number;
  stacks: ReplayStackChange[];
  /** Raid frame priority (lower first); `null`: not shown on a raid frame. */
  raidFrame: number | null;
  category: AuraCategory;
  /** The player credited with the source (a pet's or guardian's owner); `null`: no player. */
  sourcePlayer: number | null;
}

export interface ReplayRaidMarker {
  actor: number;
  /** 1..=8, the raid target icon index. */
  marker: number;
  startMs: number;
  endMs: number;
}

export interface ReplayWorldMarker {
  marker: number;
  x: number;
  y: number;
  startMs: number;
  endMs: number;
}

export interface ReplayDeath {
  actor: number;
  t: number;
  /** When the unit was alive again; `null`: dead to the end. */
  until: number | null;
}

export type EffectKind = 'beneficial' | 'harmful';

export type EffectCategory = 'raid_cd' | 'heal' | 'boss_mechanic';

/** A logged ground position, or the unit the effect moves with. */
export type EffectAnchor = { type: 'ground'; x: number; y: number } | { type: 'unit'; actor: number };

export interface AffectedSpan {
  actor: number;
  startMs: number;
  endMs: number;
}

export interface EffectInstance {
  name: string;
  spellId: number;
  caster: number;
  /** `null`: the log places it nowhere; it is only listed. */
  anchor: EffectAnchor | null;
  radiusYd: number;
  startMs: number;
  endMs: number;
  /** The anchor is the centre of the first recipients, not a logged position. */
  estimated: boolean;
  kind: EffectKind;
  category: EffectCategory;
  /** How long one evidence hit or heal counts a player as affected. */
  tickWindowMs: number;
  /** Per player, merged and inside the effect's window. */
  affected: AffectedSpan[];
}

export interface ReplayData {
  encounterId: number;
  instanceId: number;
  advancedLogging: boolean;
  durationMs: number;
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
  units: ReplayUnit[];
  tracks: ReplayTrack[];
  health: ReplayHealthTrack[];
  power: ReplayPowerTrack[];
  targets: ReplayTargetTrack[];
  casts: ReplayCast[];
  auras: ReplayAura[];
  raidMarkers: ReplayRaidMarker[];
  worldMarkers: ReplayWorldMarker[];
  effects: EffectInstance[];
  phases: Phase[];
  deaths: ReplayDeath[];
  /** Bounds of the maps the tracks are on; maps the log wrote no bounds for are left out. */
  maps: ReplayMapBounds[];
  arenaFrame: ReplayArenaFrame | null;
}

export type MeterCategory = 'damageDone' | 'healingDone' | 'damageTaken' | 'healingReceived' | 'interrupts' | 'dispels';

export interface MeterRow {
  player: number;
  amount: number;
  /** 0 for interrupts and dispels. */
  perSecond: number;
}

export type MeterEntry =
  | { kind: 'ability'; spellId: number; actorId: number; rowKind: RowKind; amount: number }
  /** `environmental`: world damage, kept apart from melee (both spell 0). */
  | { kind: 'spell'; spellId: number; environmental: boolean; amount: number }
  | { kind: 'unit'; actorId: number; amount: number };

export interface MeterData {
  durationMs: number;
  /** Players with an amount, largest first. */
  rows: MeterRow[];
  /** The expanded player's split, largest first; empty without one. */
  breakdown: MeterEntry[];
  spells: Record<string, { name: string }>;
  /** Names of the units in `breakdown`. */
  units: Record<string, string>;
}

export interface MapArtEntry {
  zone: number;
  /** `null` when the map has no floor number. */
  floor: number | null;
  raid: boolean;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
}

export interface BossPin {
  uiMapId: number;
  u: number;
  v: number;
}

export interface MapArtTable {
  maps: Record<string, MapArtEntry>;
  pins: Record<string, BossPin>;
}

/** A map image of a raid and the world it covers. */
export interface RaidMapTile {
  file: number;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
}

export interface RaidMapTable {
  build: string;
  /** By instance ID. */
  maps: Record<string, RaidMapTile[]>;
  /** By encounter ID: the floor of a room below the ground, shown instead of the raid's tiles. */
  rooms: Record<string, RaidMapTile>;
}

/** A boss room for the 3D replay: a circle of `radius` yards around `centre`. */
export interface RaidRoom {
  file: string;
  /** Instance ID. */
  raid: number;
  centre: [x: number, y: number];
  floor: number;
  radius: number;
}

export interface RaidModel {
  file: string;
  /** Yards per yard of the model. */
  scale: number;
}

export interface RaidRoomTable {
  /** By game. */
  builds: Record<string, string>;
  /** By encounter ID. */
  rooms: Record<string, RaidRoom>;
  /** Textures whose transparency is an image of its own. */
  masks: number[];
  /** By creature ID; missing in older exports. */
  models?: Record<string, RaidModel>;
  /** By class ID; missing in older exports. */
  players?: Record<string, RaidModel>;
}

export interface OverviewAbility extends AbilityRow {
  /** Pet names merged into the pet row; 0 for other rows. */
  pets: number;
}

/** Every row, largest first, summing to `total`. */
export interface SpellBreakdown<Row> {
  total: number;
  rows: Row[];
}

export type StatKey = 'strength' | 'agility' | 'stamina' | 'intellect' | 'crit' | 'haste' | 'mastery' | 'versatility' | 'avoidance' | 'leech' | 'speed' | 'armor';

export type GearSlot =
  | 'head'
  | 'neck'
  | 'shoulder'
  | 'shirt'
  | 'chest'
  | 'waist'
  | 'legs'
  | 'feet'
  | 'wrist'
  | 'hands'
  | 'finger1'
  | 'finger2'
  | 'trinket1'
  | 'trinket2'
  | 'back'
  | 'mainHand'
  | 'offHand'
  | 'ranged'
  | 'tabard';

/** `before`: logged ahead of the pull, at the log time `unixMs`. */
export type SetupSnapshot = { kind: 'pullStart' } | { kind: 'keyStart' } | { kind: 'before'; unixMs: number };

export interface SetupStat {
  key: StatKey;
  /** Crit, Haste and Versatility: the three logged values; one value otherwise. */
  values: number[];
  primary: boolean;
}

export interface GearGem {
  itemId: number;
  itemLevel: number;
}

export interface GearItem {
  slot: GearSlot;
  itemId: number;
  itemLevel: number;
  /** The permanent, temporary and third enchant as logged; 0 for none. */
  enchantIds: [number, number, number];
  gems: GearGem[];
}

export interface TalentPick {
  node: number;
  entry: number;
  rank: number;
}

export interface Setup {
  game: DataGame;
  /** Retail: the spec ID; Forever: the class ID; the key into the talent layouts. */
  layoutKey: number | null;
  snapshot: SetupSnapshot;
  stats: SetupStat[];
  gear: GearItem[];
  talents: TalentPick[];
}

/** `unsupported`: the game logs no setups the app reads. */
export type SetupState = { kind: 'unsupported' } | { kind: 'missing' } | ({ kind: 'logged' } & Setup);

/** Mirrors `crates/openlogs-service/src/overview_player_dto.rs`. */
export interface SetupRow {
  actorId: number;
  itemLevel: number | null;
  className: string | null;
  setup: SetupState;
}

/** Mirrors `crates/openlogs-service/src/overview_player_dto.rs`. */
export interface SetupTable {
  rows: SetupRow[];
}

export interface PlayerOverview {
  player: PlayerRef;
  specName: string | null;
  itemLevel: number | null;
  maxHp: number | null;
  setup: SetupState;
  damage: SpellBreakdown<OverviewAbility>;
  healing: SpellBreakdown<OverviewAbility>;
  taken: SpellBreakdown<TakenSpell>;
  deaths: PlayerDeath[];
  interrupts: Interrupt[];
  dispels: Dispel[];
  roster: PlayerRef[];
  spells: Record<string, { name: string }>;
}
