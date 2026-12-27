import { type StateCreator, create } from 'zustand';
import { api } from './api/client';
import type { ChosenLog } from './api/logSource';
import type {
  AbilityRef,
  AuraKind,
  AurasReport,
  InterruptsReport,
  ResourcesReport,
  CastsReport,
  DeathsReport,
  AbilityDetail,
  EventsPage,
  EventsPageRequest,
  ReportView,
  Timeline,
  Attribution,
  Breakdown,
  BreakdownRow,
  DamageReport,
  DamageTakenReport,
  Detail,
  Dimension,
  FilterOption,
  HealingReport,
  Kpis,
  LogView,
  MeterCategory,
  Metric,
  PlayerDetail,
  PlayerRef,
  PlayerOverview,
  PullComparison,
  PullSet,
  QuickOverview,
  RecentLog,
  ReportFilter,
  Scope,
  SetCommand,
  SetAuras,
  SetDeaths,
  SetInterrupts,
  SetOverview,
  SetProgress,
  SetPull,
  Side,
  TargetDetail,
  UnitRef,
  ReplayData,
} from './api/types';
import { rangeWindow, requestWindow, sameWindow, shownWindow, covers, windowSpan } from './components/views/zoomGeometry';
import { rangeInPull } from './components/reports/rangeGeometry';
import { type GameDataManifest, gameDataManifest } from './gameData';
import { replayClock } from './components/replay/replayClock';
import { t } from './i18n/i18n';
import { rowValue } from './components/filters/labels';
import { APP_VERSION } from './build';
import { setCurrentLog } from './currentGame';
import { followUpdate, type LiveNotice, liveNoticeOf } from './pulls/follow';
import { effectiveView, lanesOf } from './reportViews';
import { type FilterTab, isFilterTab, SIDES } from './scopeSides';
import { readStored, writeStored } from './storage';
import { type ThemeMode, type ThemeName, readTheme, readThemeMode, storeTheme, storeThemeMode } from './theme';
import { normalizeUiSize, readUiSize, storeUiSize } from './uiScale';
import { type AvailableUpdate, fetchUpdate } from './updateCheck';

const HIDE_ABORTED_KEY = 'hideAborted';
const AUG_DELTA_KEY = 'showAugDelta';
const COLOR_BY_TARGET_KEY = 'colorByTarget';
const HIDE_PROCS_KEY = 'hideProcs';
const INCLUDE_OVERKILL_KEY = 'includeOverkill';
const LIVE_REFRESH_KEY = 'liveRefresh';
const UPDATE_CHECK_KEY = 'updateCheck';
const DISMISSED_UPDATE_KEY = 'dismissedUpdate';
const FOLLOW_TICK_MS = 2000;
/** A log quiet for this long has its last pull settled, as if the log ended there. */
const SETTLE_AFTER_MS = 30_000;
const MAX_FAILED_REFRESHES = 5;
export type FightTab =
  | 'overview'
  | 'damage'
  | 'healing'
  | 'taken'
  | 'deaths'
  | 'casts'
  | 'buffs'
  | 'interrupts'
  | 'resources'
  | 'replay';
export type ReplaySpeed = 0.5 | 1 | 2 | 4;
export type ReplayLayers = { map: boolean; grid: boolean; effects: boolean; worldMarkers: boolean; facing: boolean; names: boolean; casts: boolean };
export type ReplayFilters = { players: boolean; pets: boolean; bosses: boolean; adds: boolean; hidden: number[] };
export type ReplayView = '2d' | '3d';
export type ReplayState = {
  time: number;
  playing: boolean;
  speed: ReplaySpeed;
  selected: number | null;
  /** The picked view; a pull without a room shows 2D either way. */
  view: ReplayView;
  layers: ReplayLayers;
  filters: ReplayFilters;
  split: boolean;
  splitWidth: number;
  follow: boolean;
  rangeOpen: boolean;
  allAuras: boolean;
  meter: ReplayMeter;
};
export type MeterMode = 'cumulative' | 'window';
export type MeterWindowMs = 5000 | 10000 | 30000;
export type ReplayMeter = { category: MeterCategory; mode: MeterMode; windowMs: MeterWindowMs };

const REPLAY_KEY = 'replay';
const REPLAY_SPEEDS: ReplaySpeed[] = [0.5, 1, 2, 4];
export const METER_CATEGORIES: MeterCategory[] = ['damageDone', 'healingDone', 'damageTaken', 'healingReceived', 'interrupts', 'dispels'];
export const METER_WINDOWS: MeterWindowMs[] = [5000, 10000, 30000];
const DEFAULT_REPLAY_METER: ReplayMeter = { category: 'damageDone', mode: 'cumulative', windowMs: 10000 };
const DEFAULT_SPLIT_WIDTH = 480;
const REPLAY_TICK_MS = 100;
export type MetricTab = 'damage' | 'healing' | 'taken';
export const isMetricTab = (tab: FightTab): tab is MetricTab => tab === 'damage' || tab === 'healing' || tab === 'taken';

function showsWholeRun({ log, view }: Pick<State, 'log' | 'view'>): boolean {
  if (view.kind !== 'fight') return false;
  const { fightIndex } = view;
  return log?.fights.find((fight) => fight.index === fightIndex)?.run != null;
}

/** Whole runs and pull sets have no replay; the boss pulls inside runs have one. */
export function replayOffered(s: Pick<State, 'log' | 'view'>): boolean {
  return s.view.kind !== 'set' && !showsWholeRun(s);
}

/** Whole runs have no death cutoff; a set cuts each of its pulls at its own death. */
export function cutoffOffered(s: Pick<State, 'log' | 'view'>): boolean {
  return !showsWholeRun(s);
}

/** The death cutoff while it cuts the open single pull, else `null`. */
export const pullCutDeath = (s: Pick<State, 'overview' | 'deathCutoff'>): number | null => (s.overview?.timeline.cutoffMs != null ? s.deathCutoff : null);

/** Where the analysed part of the pull ends: a millisecond after the cut death, so that death's millisecond stays in. */
export function analysedEndMs(overview: QuickOverview): number {
  const { durationMs, cutoffMs } = overview.timeline;
  return cutoffMs === null ? durationMs : Math.min(durationMs, cutoffMs + 1);
}

export const SET_TABS: readonly FightTab[] = ['overview', 'damage', 'healing', 'taken', 'deaths', 'casts', 'buffs', 'interrupts'];

/** Whether the shown pull or set has `tab`. */
export function tabOffered(s: Pick<State, 'log' | 'view'>, tab: FightTab): boolean {
  if (tab === 'replay') return replayOffered(s);
  return s.view.kind !== 'set' || SET_TABS.includes(tab);
}

/** The replay shows beside the report: the split is on and the shown fight has a replay. */
export const replaySplitShown = (state: Pick<State, 'log' | 'view' | 'replay'>): boolean => state.replay.split && replayOffered(state);

/** The view filters by role: `own` is the perspective's side (Damage Taken: the target), `other` the side it faces. */
export interface Filters {
  perspective: Side;
  own: UnitRef[];
  other: UnitRef[];
  ability: AbilityRef[];
}
const EMPTY_FILTERS: Filters = { perspective: 'friendly', own: [], other: [], ability: [] };

/** The player the own side holds when it holds exactly one, viewed as friendlies. */
function focusOf({ perspective, own }: Filters): number | null {
  return perspective === 'friendly' && own.length === 1 && own[0].kind === 'player' ? own[0].actorId : null;
}

/** A player can be focused in a single pull; a set or the comparison has no focus. */
export const focusOffered = (s: Pick<State, 'view' | 'comparison'>): boolean => s.view.kind === 'fight' && s.comparison === null;

/** The player the shown pull is narrowed to. */
export function focusedPlayer(s: Pick<State, 'view' | 'comparison' | 'filters'>): number | null {
  return focusOffered(s) ? focusOf(s.filters) : null;
}

/** The focused player's own page shows: the player's overview on the Overview tab, Damage Done or Healing page in the table view; no sub-page on top. */
export function playerViewShown(s: Pick<State, 'view' | 'comparison' | 'filters' | 'tab' | 'details' | 'reportView'>): boolean {
  if (focusedPlayer(s) === null || s.details.length > 0) return false;
  if (s.tab === 'overview') return true;
  return (s.tab === 'damage' || s.tab === 'healing') && effectiveView(s.tab, false, s.reportView) === 'table';
}

function seenFrom(filters: Filters, perspective: Side): Filters {
  return filters.perspective === perspective ? filters : { perspective, own: filters.other, other: filters.own, ability: [] };
}

/** `filters` focused on `player`, seen as friendlies; `null` removes a focus and leaves any other own-side selection. */
function withFocus(filters: Filters, player: number | null): Filters {
  if (focusOf(filters) === player) return filters;
  if (player === null) return { ...filters, own: [] };
  return { ...seenFrom(filters, 'friendly'), own: [{ kind: 'player', actorId: player }] };
}

/** Tabs without filters map the roles like Damage Done. */
const sidesOf = (tab: FightTab) => SIDES[isFilterTab(tab) ? tab : 'damage'];
const NONE: UnitRef[] = [];

function scopeOf({ perspective, own, other, ability }: Filters, tab: FightTab): Scope {
  const sides = sidesOf(tab);
  const unit = (dimension: 'source' | 'target') => (sides.own === dimension ? own : sides.other === dimension ? other : NONE);
  return { perspective, source: unit('source'), target: unit('target'), ability };
}

/**
 * The page filter as a detail page of `tab` (Damage Done or Healing, friendly players and enemies)
 * reads it: an Enemies view hands its selections over by side. The core keeps what the page applies.
 */
export function pageScope(filters: Filters, tab: 'damage' | 'healing'): Scope {
  const friendly = filters.perspective === 'friendly' ? filters : { ...filters, own: filters.other, other: filters.own };
  return scopeOf({ ...friendly, perspective: 'friendly' }, tab);
}

/** The view's dimension behind a detail page's `dimension`, the inverse of `pageScope`. */
export function viewDimension(dimension: Dimension, perspective: Side): Dimension {
  if (perspective === 'friendly' || dimension === 'ability') return dimension;
  return dimension === 'source' ? 'target' : 'source';
}

const roleOf = (dimension: Dimension, tab: FightTab) => (dimension === 'ability' ? 'ability' : dimension === sidesOf(tab).own ? 'own' : 'other');

/** The tab's grouping: the user's choice, else the tab's default. */
export const groupOf = (grouping: Partial<Record<FilterTab, Dimension>>, tab: FilterTab): Dimension => grouping[tab] ?? SIDES[tab].rows[0];

/** The scope of `state`'s filters and tab; the current object while it still matches. */
function derivedScope(state: State): Scope {
  const next = scopeOf(state.filters, state.tab);
  const { scope } = state;
  const same = next.perspective === scope.perspective && next.source === scope.source && next.target === scope.target && next.ability === scope.ability;
  return same ? scope : next;
}
const sentDeathCutoff = (s: Pick<State, 'deathCutoff' | 'log' | 'view'>) => (cutoffOffered(s) ? s.deathCutoff : null);

/** The range a request sends; one that reaches the analysed end stays open, so the last events count as they do for the whole pull. */
function reportFilter(s: Pick<State, 'range' | 'attribution' | 'includeOverkill' | 'deathCutoff' | 'overview' | 'log' | 'view'>): ReportFilter {
  const { range } = s;
  const end = s.overview ? analysedEndMs(s.overview) : undefined;
  const endMs = range === null || (end !== undefined && range.endMs >= end) ? null : range.endMs;
  return { startMs: range?.startMs ?? null, endMs, attribution: s.attribution, includeOverkill: s.includeOverkill, deathCutoff: sentDeathCutoff(s) };
}
export interface TimeRange {
  startMs: number;
  endMs: number;
}

export type ReportData =
  | { tab: 'damage'; data: DamageReport }
  | { tab: 'healing'; data: HealingReport }
  | { tab: 'taken'; data: DamageTakenReport }
  | { tab: 'player'; data: PlayerDetail }
  | { tab: 'playerOverview'; data: PlayerOverview }
  | { tab: 'ability'; data: AbilityDetail }
  | { tab: 'target'; data: TargetDetail }
  | { tab: 'deaths'; data: DeathsReport | SetDeaths }
  | { tab: 'casts'; data: CastsReport }
  | { tab: 'buffs'; data: AurasReport | SetAuras }
  | { tab: 'interrupts'; data: InterruptsReport | SetInterrupts }
  | { tab: 'resources'; data: ResourcesReport }
  | { tab: 'overview'; data: QuickOverview };

export type View = { kind: 'start' } | { kind: 'fight'; fightIndex: number } | { kind: 'set'; set: PullSet };
/** A pull or a set: what a fight screen shows. */
export type OpenView = Exclude<View, { kind: 'start' }>;

/** The page shown, as one step of the back and forward history. */
export interface Nav {
  logId: string | null;
  view: View;
  tab: FightTab;
  details: Detail[];
  detailOrigin: FightTab | null;
  comparison: { a: number; b: number } | null;
  focus: number | null;
  /** Kept with the step but no step of their own: Back over a pull switch brings back the earlier pull's. */
  reportView: ReportView;
  deathCutoff: number | null;
}

export function navOf(state: Pick<State, 'log' | 'view' | 'tab' | 'details' | 'detailOrigin' | 'comparison' | 'filters' | 'reportView' | 'deathCutoff'>): Nav {
  const { log, view, tab, details, detailOrigin, comparison, reportView, deathCutoff } = state;
  return {
    logId: log?.id ?? null,
    view,
    tab,
    details,
    detailOrigin,
    comparison: comparison && { a: comparison.a, b: comparison.b },
    focus: focusedPlayer(state),
    reportView,
    deathCutoff,
  };
}

const sameView = (a: View, b: View) => JSON.stringify(a) === JSON.stringify(b);

/** Where keyboard focus goes after a navigation: a page title, the comparison title or the active tab. */
export type FocusTarget = 'start' | 'fight' | 'page' | 'tab' | 'compare';

export type CastsSortKey = 'amount' | 'uptime' | 'cpm';
export interface CastsSort {
  key: CastsSortKey;
  desc: boolean;
}
const DEFAULT_CASTS_SORT: CastsSort = { key: 'amount', desc: true };

/** The views' toggles; kept for the session. */
export interface ViewToggles {
  /** Events of Casts: list begin casts with their outcome. */
  beginCasts: boolean;
  /** Casts: list rejected inputs, logged for the logging player only. */
  rejected: boolean;
  /** Timeline of Damage Taken: draw every hit. */
  hits: boolean;
}
const NO_TOGGLES: ViewToggles = { beginCasts: false, rejected: false, hits: false };
export type EventsLayout = 'grid' | 'text';
/** Rows of an Events page. */
export const EVENTS_PAGE_ROWS = 60;

/** A pull comparison, shown instead of the pull's tabs. */
export interface ComparisonState {
  /** Log indices of the earlier and the later pull; the shown pull is one of them. */
  a: number;
  b: number;
  data: PullComparison | null;
  loading: boolean;
  error: string | null;
  /** Aug mode, overkill rule and death cutoff the pull's report was calculated with; Back recalculates it after a change. */
  reportAttribution: Attribution;
  reportIncludeOverkill: boolean;
  reportDeathCutoff: number | null;
}

/** The log being opened; `totalBytes` is `null` until its size is known. */
export interface Opening {
  file: string;
  bytesRead: number;
  totalBytes: number | null;
}

type Store = State & Actions;
type SetState = (partial: Partial<Omit<State, 'scope'>>) => void;

interface State {
  filters: Filters;
  /** The filters as the core scope of the current tab; the same object until one of them or the tab's sides change. */
  scope: Scope;
  /** The groupings the user chose per tab. */
  grouping: Partial<Record<FilterTab, Dimension>>;
  breakdown: Breakdown | null;
  recent: RecentLog[];
  log: LogView | null;
  /** The log being opened, for the drop zone status. */
  opening: Opening | null;
  error: string | null;
  hideAborted: boolean;
  view: View;
  overview: QuickOverview | null;
  /** The open set's pulls with their own figures. */
  setPulls: SetPull[] | null;
  /** How far the running pass over the set's pulls is; `null` when none runs. */
  setProgress: SetProgress | null;
  fightLoading: boolean;
  /** Why the current pull could not be loaded. */
  fightError: string | null;
  tab: FightTab;
  attribution: Attribution;
  /** Damage counts the overkill of killing hits; remembered for every log. */
  includeOverkill: boolean;
  /** `null` = the whole pull. */
  range: TimeRange | null;
  /** Every view ends at this player death of the pull (of each pull in a set); `null` = the whole pull. Kept per pull. */
  deathCutoff: number | null;
  /** The death cutoff the shown overview was read with; it lags `deathCutoff` while a new one loads. */
  overviewCutoff: number | null;
  report: ReportData | null;
  reportLoading: boolean;
  /** The Overview's figures for the range, loaded with the report of a tab whose header shows them. */
  rangeKpis: Kpis | null;
  reportError: string | null;
  /** The Timeline or Events request failed; the table's report is unaffected. */
  viewError: string | null;
  viewLoading: boolean;
  showAugDelta: boolean;
  /** Damage Done and Healing colour their bars by target (healing: by the healed players' role). */
  colorByTarget: boolean;
  /** Casts tab: hide curated procs and passive triggers unless an ability is selected. */
  hideProcs: boolean;
  theme: ThemeName;
  themeMode: ThemeMode;
  uiSize: number;
  /** Casts tab: the chosen row's key (`null` = the top row) and the spell sort; kept per pull. */
  castsRow: string | null;
  castsSort: CastsSort;
  /** Buffs & Debuffs tab: buffs or debuffs on the perspective's side. */
  auraKind: AuraKind;
  /** The view of the report tabs; kept across tabs, reset per pull. */
  reportView: ReportView;
  /** The timeline's window inside the range; `null` = the first 20 s of the range. */
  zoom: TimeRange | null;
  /** The lane dimension the user chose per tab. */
  lanes: Partial<Record<FilterTab, Dimension>>;
  /** The first row of each tab's Events page; a filter change starts over. */
  eventsOffset: Partial<Record<FilterTab, number>>;
  viewToggles: ViewToggles;
  eventsLayout: EventsLayout;
  /** The shown tab's timeline or Events page, loaded with its report. */
  timeline: Timeline | null;
  events: EventsPage | null;
  /** Drilldown stack; the last entry is shown instead of the report. */
  details: Detail[];
  /** Tab a detail stack was opened from; shown again once the stack is empty. */
  detailOrigin: FightTab | null;
  /** Death the Deaths tab shows: a cross-link target or the user's choice. */
  focusDeath: { player: number; t: number; fight: number | null } | null;
  /** Open pull comparison; `null` shows the pull's tabs. Tab, range and details stay as they were. */
  comparison: ComparisonState | null;
  /**
   * Focus requested by the last navigation; the element that renders for it takes it once.
   * A failed load or a range, Aug-mode or scope change drops a request nobody took.
   */
  focusRequest: FocusTarget | null;
  settingsOpen: boolean;
  /** The shipped game data for the dialog; `null` until loaded, or when the app has none. */
  gameData: GameDataManifest | null;
  gameDataLoading: boolean;
  replay: ReplayState;
  /** The shown pull's replay bundle; loaded on first use. */
  replayData: ReplayData | null;
  replayRequest: number;
  /** Why the current pull's replay could not be loaded. */
  replayError: string | null;
  /** Follow the open log while the game appends to it; remembered for every log. */
  liveRefresh: boolean;
  /** The shown log can be read again as it grows. */
  canFollow: boolean;
  /** What the view moved on to by itself. */
  liveNotice: LiveNotice | null;
  /** Ask GitHub for a newer release; desktop app only. */
  updateCheck: boolean;
  availableUpdate: AvailableUpdate | null;
  /** The version whose notice was closed. */
  dismissedUpdate: string | null;
  /** The last page change replaces the shown history step instead of adding one; the history follower clears it. */
  navReplace: boolean;
}

interface Actions {
  setPerspective(side: Side): Promise<void>;
  select(dimension: Dimension, value: UnitRef | AbilityRef | null): Promise<void>;
  /** Narrows `dimension` to `row`; a pet ability row also narrows the sources to its pets. */
  showOnly(dimension: Dimension, row: BreakdownRow): Promise<void>;
  clearFilters(): Promise<void>;
  /** Clears the selections behind a detail page's dimensions and keeps the rest. */
  clearPageFilter(dimensions: Dimension[]): Promise<void>;
  setGrouping(dimension: Dimension): Promise<void>;
  /** `wanted`: whether the caller still needs the list; a set's pass over its pulls stops once it does not. */
  filterOptions(dimension: Dimension, wanted?: () => boolean): Promise<FilterOption[]>;
  refreshRecent(): Promise<void>;
  openLog(chosen: ChosenLog): Promise<void>;
  openRecent(entry: RecentLog): Promise<void>;
  removeRecent(entry: RecentLog): Promise<void>;
  setHideAborted(hide: boolean): void;
  openFight(fightIndex: number): Promise<void>;
  openSet(set: PullSet): Promise<void>;
  /** Shows another pull or set on the page shown, where that page exists there. */
  switchTo(view: OpenView): Promise<void>;
  /** Shows a page of the back and forward history again. */
  restoreNav(nav: Nav): Promise<void>;
  backToPulls(): void;
  cancelSet(): void;
  dismissError(): void;
  showError(message: string): void;
  /** `focus`: where focus goes once the tab shows (the pull breadcrumb: the Overview title). */
  setTab(tab: FightTab, focus?: FocusTarget | null): Promise<void>;
  setAttribution(attribution: Attribution): Promise<void>;
  setIncludeOverkill(include: boolean): Promise<void>;
  /** A range past the new analysed end is cut there, or dropped once too little of it is left; a zoom outside the new window is dropped. */
  setDeathCutoff(n: number | null): Promise<void>;
  setRange(range: TimeRange | null): Promise<void>;
  setShowAugDelta(show: boolean): void;
  setColorByTarget(on: boolean): void;
  setHideProcs(hide: boolean): Promise<void>;
  setTheme(theme: ThemeName): void;
  setThemeMode(mode: ThemeMode): void;
  setUiSize(percent: number): void;
  selectCastsRow(key: string): void;
  setCastsSort(sort: CastsSort): void;
  setAuraKind(kind: AuraKind): Promise<void>;
  setReportView(view: ReportView): Promise<void>;
  /** Moves the timeline's window; `refreshTimeline` loads what it needs. */
  setZoom(zoom: TimeRange | null): void;
  /** Loads the timeline when the loaded window no longer serves the shown one. */
  refreshTimeline(): Promise<void>;
  setLanes(dimension: Dimension): Promise<void>;
  setViewToggle(toggle: keyof ViewToggles, on: boolean): Promise<void>;
  setEventsLayout(layout: EventsLayout): void;
  showEventsPage(offset: number): Promise<void>;
  /** The Events view at the page that holds `t`. */
  showEventsAt(t: number): Promise<void>;
  /** Asks again for the view the last view request asked for. */
  retryView(): Promise<void>;
  /** Narrows the shown pull to `player` in the shown tab, as a friendly; `null` shows every player again. */
  focusPlayer(player: number | null): Promise<void>;
  /** An ability of the focused player. */
  openAbility(spellId: number, pet: string | null): Promise<void>;
  openTarget(name: string): Promise<void>;
  openDeathRecap(player: number, t: number): Promise<void>;
  selectDeath(player: number, t: number, fight?: number | null): void;
  openAbilityOf(player: number, spellId: number, tab: 'damage' | 'healing'): Promise<void>;
  back(): Promise<void>;
  /** Shows the page at `depth` of the detail stack (a breadcrumb link); the pages above it close. */
  showDetailAt(depth: number): Promise<void>;
  closeDetail(): Promise<void>;
  consumeFocus(): void;
  openComparison(other: number): Promise<void>;
  closeComparison(): Promise<void>;
  openSettings(): Promise<void>;
  closeSettings(): void;
  loadGameDataStatus(): Promise<void>;
  loadReplay(): Promise<void>;
  setReplayTime(ms: number): void;
  toggleReplayPlay(): void;
  setReplaySpeed(speed: ReplaySpeed): void;
  selectReplayUnit(id: number | null): void;
  setReplayLayer(layer: keyof ReplayLayers, on: boolean): void;
  setReplayFilter(filters: Partial<ReplayFilters>): void;
  setReplaySplit(on: boolean): void;
  setReplaySplitWidth(width: number): void;
  setReplayRangeOpen(open: boolean): void;
  setReplayAllAuras(all: boolean): void;
  setReplayMeter(meter: Partial<ReplayMeter>): void;
  setReplayView(view: ReplayView): void;
  setReplayFollow(on: boolean): void;
  openReplayAt(ms: number): void;
  setLiveRefresh(on: boolean): void;
  dismissLiveNotice(): void;
  setUpdateCheck(on: boolean): void;
  checkForUpdate(): Promise<void>;
  dismissUpdate(): void;
}

function readFlag(key: string, fallback: boolean): boolean {
  const value = readStored(key);
  return value === null ? fallback : value === 'true';
}

function writeFlag(key: string, value: boolean) {
  writeStored(key, String(value));
}

const DEFAULT_REPLAY_LAYERS: ReplayLayers = { map: true, grid: false, effects: true, worldMarkers: true, facing: false, names: true, casts: true };
const DEFAULT_REPLAY_FILTERS: ReplayFilters = { players: true, pets: false, bosses: true, adds: true, hidden: [] };

function readReplayState(): ReplayState {
  const state: ReplayState = {
    time: 0,
    playing: false,
    speed: 1,
    selected: null,
    view: '2d',
    layers: DEFAULT_REPLAY_LAYERS,
    filters: DEFAULT_REPLAY_FILTERS,
    split: false,
    splitWidth: DEFAULT_SPLIT_WIDTH,
    follow: false,
    rangeOpen: false,
    allAuras: false,
    meter: DEFAULT_REPLAY_METER,
  };
  const raw = readStored(REPLAY_KEY);
  if (raw === null) return state;
  try {
    const stored = JSON.parse(raw) as Partial<Record<string, unknown>>;
    const flags = <T extends object>(defaults: T, value: unknown): T => {
      const read = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>;
      return Object.fromEntries(Object.entries(defaults).map(([key, fallback]) => [key, typeof read[key] === 'boolean' ? read[key] : fallback])) as T;
    };
    return {
      ...state,
      view: stored.view === '3d' ? '3d' : '2d',
      layers: flags(DEFAULT_REPLAY_LAYERS, stored.layers),
      filters: { ...flags({ ...DEFAULT_REPLAY_FILTERS, hidden: undefined }, stored.filters), hidden: [] } as ReplayFilters,
      speed: REPLAY_SPEEDS.find((speed) => speed === stored.speed) ?? 1,
      split: stored.split === true,
      splitWidth: typeof stored.splitWidth === 'number' && stored.splitWidth > 0 ? stored.splitWidth : DEFAULT_SPLIT_WIDTH,
      rangeOpen: stored.rangeOpen === true,
      allAuras: stored.allAuras === true,
      meter: readMeter(stored.meter),
    };
  } catch {
    return state;
  }
}

function readMeter(value: unknown): ReplayMeter {
  const stored = (typeof value === 'object' && value !== null ? value : {}) as Partial<Record<keyof ReplayMeter, unknown>>;
  return {
    category: METER_CATEGORIES.find((category) => category === stored.category) ?? DEFAULT_REPLAY_METER.category,
    mode: stored.mode === 'window' ? 'window' : 'cumulative',
    windowMs: METER_WINDOWS.find((windowMs) => windowMs === stored.windowMs) ?? DEFAULT_REPLAY_METER.windowMs,
  };
}

function writeReplayState({ view, layers, filters: { hidden: _hidden, ...filters }, speed, split, splitWidth, rangeOpen, allAuras, meter }: ReplayState) {
  writeStored(REPLAY_KEY, JSON.stringify({ view, layers, filters, speed, split, splitWidth, rangeOpen, allAuras, meter }));
}

export function initialState(): State {
  return {
    filters: EMPTY_FILTERS,
    scope: scopeOf(EMPTY_FILTERS, 'overview'),
    grouping: {},
    breakdown: null,
    recent: [],
    log: null,
    opening: null,
    error: null,
    hideAborted: readFlag(HIDE_ABORTED_KEY, true),
    view: { kind: 'start' },
    overview: null,
    setPulls: null,
    setProgress: null,
    fightLoading: false,
    fightError: null,
    tab: 'overview',
    attribution: 'reattributed',
    includeOverkill: readFlag(INCLUDE_OVERKILL_KEY, false),
    range: null,
    deathCutoff: null,
    overviewCutoff: null,
    report: null,
    reportLoading: false,
    rangeKpis: null,
    reportError: null,
    viewError: null,
    viewLoading: false,
    showAugDelta: readFlag(AUG_DELTA_KEY, false),
    colorByTarget: readFlag(COLOR_BY_TARGET_KEY, false),
    hideProcs: readFlag(HIDE_PROCS_KEY, true),
    theme: readTheme(),
    themeMode: readThemeMode(),
    uiSize: readUiSize(),
    castsRow: null,
    castsSort: DEFAULT_CASTS_SORT,
    auraKind: 'buffs',
    reportView: 'table',
    zoom: null,
    lanes: {},
    eventsOffset: {},
    viewToggles: NO_TOGGLES,
    eventsLayout: 'grid',
    timeline: null,
    events: null,
    details: [],
    detailOrigin: null,
    focusDeath: null,
    comparison: null,
    focusRequest: null,
    settingsOpen: false,
    gameData: null,
    gameDataLoading: false,
    replay: readReplayState(),
    replayData: null,
    replayRequest: 0,
    replayError: null,
    liveRefresh: readFlag(LIVE_REFRESH_KEY, true),
    canFollow: false,
    liveNotice: null,
    updateCheck: readFlag(UPDATE_CHECK_KEY, true),
    availableUpdate: null,
    dismissedUpdate: readStored(DISMISSED_UPDATE_KEY),
    navReplace: false,
  };
}

let reportRequest = 0;
let viewRequest = 0;
/** Changes with every view request that asks for more than another window: a superseded timeline of the same value answers the same query. */
let viewQuery = 0;
let updateCheckRunning: Promise<void> | null = null;
/** The view request whose timeline is shown. */
let shownTimelineRequest = 0;
let logRequest = 0;
let recentRequest = 0;
let shownRecentRequest = 0;
let fightRequest = 0;
let overviewRequest = 0;
let comparisonRequest = 0;
let setPass = 0;
/** The pass whose progress is shown. */
let reading: { pass: number; current: () => boolean } | null = null;
type SetOverviewOptions = Pick<ReportFilter, 'includeOverkill' | 'deathCutoff'>;
const sameOverviewOptions = (a: SetOverviewOptions, b: SetOverviewOptions) => a.includeOverkill === b.includeOverkill && a.deathCutoff === b.deathCutoff;
/** The options of the set overview shown, or of the first one being read. */
let setOverviewShown: SetOverviewOptions | null = null;
/** The pull load a switch started: a switch overtaking it replaces its step, one overtaking any other load adds a step. */
let switchRequest = 0;
/** The latest history restore; an older one stops at its next await. */
let navRequest = 0;
/** The roster the detail stack's and the focus's player ids belong to while `overview` is empty; `null` while a restored stack's pull loads. */
let detailRoster: PlayerRef[] | null = null;
interface SetCache {
  fightRequest: number;
  results: Map<string, unknown[]>;
  pending: Map<string, { promise: Promise<unknown[]>; wanters: Set<() => boolean> }>;
}
/** The open set's merged results by query, and the filter-option passes still reading; each pass reads every pull. */
let setCache: SetCache = { fightRequest: 0, results: new Map(), pending: new Map() };
let replayRequest = 0;
/** The pull a replay load is in flight for; `null` when none. */
let replayLoadingFor: string | null = null;
let replayTicker: ReturnType<typeof setInterval> | null = null;
/** The focus the shown replay tab has selected; a reload for anything else keeps a unit the user picked since. */
let replayFocus: number | null = null;

const replayKey = (logId: string, fight: number) => `${logId}#${fight}`;

function stopReplayTicker() {
  if (replayTicker !== null) clearInterval(replayTicker);
  replayTicker = null;
}

/** Selects the focused unit once the replay tab shows it, also after a new pull or focus. */
function selectFocusInReplay(get: () => Store, tab: FightTab, focus: number | null) {
  const shown = tab === 'replay' ? focus : null;
  if (shown !== null && shown !== replayFocus) get().selectReplayUnit(shown);
  replayFocus = shown;
}

/** The replay's time window: the selected range, else the pull up to its analysed end. */
function replayWindow(state: Pick<State, 'range' | 'replayData' | 'overview'>): { startMs: number; endMs: number } {
  if (state.range) return state.range;
  const durationMs = state.replayData?.durationMs ?? Infinity;
  return { startMs: 0, endMs: state.overview ? Math.min(durationMs, analysedEndMs(state.overview)) : durationMs };
}

/** Pauses the clock and makes an in-flight replay load stale; the next pull starts at 0. */
function dropReplay(set: SetState, get: () => State) {
  replayRequest += 1;
  replayLoadingFor = null;
  replayFocus = null;
  stopReplayTicker();
  replayClock.pause();
  replayClock.seek(0);
  set({ replayData: null, replayError: null, replayRequest, replay: { ...get().replay, time: 0, playing: false, selected: null, follow: false, filters: { ...get().replay.filters, hidden: [] } } });
}

/** Makes an in-flight pull load stale. */
function dropPendingFight() {
  fightRequest += 1;
}

/** Makes every in-flight report and view request stale and clears the view's pending state. */
function dropPendingReports(set: SetState) {
  reportRequest += 1;
  viewRequest += 1;
  viewQuery += 1;
  set({ viewLoading: false, viewError: null });
}

/** Makes an in-flight comparison stale. */
function dropPendingComparison() {
  comparisonRequest += 1;
}

/** What a pull or set load keeps of the page shown: nothing, the page (a switch), or what following a live log keeps. */
type ViewCarry = 'none' | 'page' | 'live';

function carriedPage(shown: State, view: View, carry: ViewCarry): Partial<State> {
  if (carry === 'none') return {};
  const target = { log: shown.log, view };
  const pullToPull = shown.view.kind === 'fight' && view.kind === 'fight';
  return {
    tab: tabOffered(target, shown.tab) ? shown.tab : 'overview',
    reportView: view.kind === 'set' ? 'table' : shown.reportView,
    deathCutoff: cutoffOffered(target) ? shown.deathCutoff : null,
    focusRequest: null,
    ...(pullToPull ? { filters: withFocus(EMPTY_FILTERS, focusedPlayer(shown)) } : {}),
    ...(pullToPull && carry === 'page'
      ? {
          details: shown.details,
          detailOrigin: shown.detailOrigin !== null && tabOffered(target, shown.detailOrigin) ? shown.detailOrigin : null,
        }
      : {}),
    ...(carry === 'live' ? { navReplace: true } : {}),
  };
}

/** Leaves the shown pull, set or comparison for `view`, whose overview starts loading; returns the load's token. */
function startFightLoad(set: SetState, get: () => State, view: View, carry: ViewCarry = 'none', page: Partial<State> = {}): number {
  const request = ++fightRequest;
  const carried = carriedPage(get(), view, carry);
  dropPendingReports(set);
  dropPendingComparison();
  dropReplay(set, get);
  set({
    view,
    overview: null,
    setPulls: null,
    setProgress: null,
    fightLoading: true,
    fightError: null,
    error: null,
    tab: 'overview',
    range: null,
    deathCutoff: null,
    overviewCutoff: null,
    filters: EMPTY_FILTERS,
    breakdown: null,
    report: null,
    reportError: null,
    reportLoading: false,
    rangeKpis: null,
    details: [],
    detailOrigin: null,
    focusDeath: null,
    comparison: null,
    focusRequest: 'fight',
    castsRow: null,
    castsSort: DEFAULT_CASTS_SORT,
    reportView: 'table',
    zoom: null,
    eventsOffset: {},
    events: null,
    timeline: null,
    ...carried,
    ...page,
  });
  return request;
}

/** Closes the detail pages: the tab they were opened from shows. */
const tabPage = ({ detailOrigin, tab }: Pick<State, 'detailOrigin' | 'tab'>): Partial<State> => ({ details: [], tab: detailOrigin ?? tab, detailOrigin: null });

/** `player` of `from` found again by name in `to`; `null` unless the player is there exactly once. */
function playerIn(player: number, from: PlayerRef[], to: PlayerRef[]): number | null {
  const name = from.find((ref) => ref.actorId === player)?.name;
  const matches = to.filter((ref) => ref.name === name);
  return name !== undefined && matches.length === 1 ? matches[0].actorId : null;
}

/** The roster the shown player ids belong to, also while a switched pull still loads. */
function shownRoster({ overview }: Pick<State, 'overview'>): PlayerRef[] {
  if (overview) detailRoster = overview.players;
  return detailRoster ?? [];
}

/** Reads the overview of the pull a switch or a followed log moves to; the focus moves along by name from `from`. */
async function loadMovedPull(get: () => State, logId: string, fightIndex: number, from: PlayerRef[], current: () => boolean) {
  const filter = reportFilter(get());
  const overview = await api.quickOverview(logId, fightIndex, filter);
  if (current()) detailRoster = overview.players;
  const focus = focusedPlayer(get());
  const { filters } = get();
  const focused = withFocus(filters, focus === null ? null : playerIn(focus, from, overview.players));
  // The step written when the load started holds the old pull's id; the corrected focus replaces it.
  const focusMoved: Partial<State> = focused === filters ? {} : { filters: focused, navReplace: true };
  return { overview, filter, focusMoved };
}

/** The detail stack with each player found again by name in `to`; empty once a player is not there exactly once. */
function carriedDetails(details: Detail[], from: PlayerRef[], to: PlayerRef[]): Detail[] {
  const carried = details.map((detail) => {
    if (detail.kind === 'target') return detail;
    const player = playerIn(detail.player, from, to);
    return player === null ? null : { ...detail, player };
  });
  return carried.some((detail) => detail === null) ? [] : (carried as Detail[]);
}

/** The pull list of the open log; `navReplace`: the move replaces the shown history step. */
function showPullList(set: SetState, get: () => State, navReplace = false) {
  dropPendingFight();
  dropPendingReports(set);
  dropPendingComparison();
  dropReplay(set, get);
  set({
    view: { kind: 'start' },
    overview: null,
    setPulls: null,
    setProgress: null,
    fightLoading: false,
    fightError: null,
    tab: 'overview',
    range: null,
    deathCutoff: null,
    overviewCutoff: null,
    report: null, breakdown: null,
    rangeKpis: null,
    reportError: null,
    reportLoading: false,
    details: [],
    detailOrigin: null,
    focusDeath: null,
    comparison: null,
    focusRequest: 'start',
    castsRow: null,
    castsSort: DEFAULT_CASTS_SORT,
    reportView: 'table',
    zoom: null,
    eventsOffset: {},
    events: null,
    timeline: null,
    ...(navReplace ? { navReplace } : {}),
  });
}

async function showComparison(get: () => Store, set: SetState, other: number, navReplace = false) {
  const { view, filters, attribution, includeOverkill, deathCutoff } = get();
  if (view.kind !== 'fight' || other === view.fightIndex) return;
  const [a, b] = other < view.fightIndex ? [other, view.fightIndex] : [view.fightIndex, other];
  const unfocused = withFocus(filters, null);
  set({
    comparison: { a, b, data: null, loading: true, error: null, reportAttribution: attribution, reportIncludeOverkill: includeOverkill, reportDeathCutoff: deathCutoff },
    ...(unfocused === filters ? {} : { filters: unfocused, eventsOffset: {} }),
    focusRequest: 'compare',
    ...(navReplace ? { navReplace } : {}),
  });
  // Closing the comparison shows the pull's page for every player, so that page loads underneath.
  await Promise.all([loadComparison(get, set), unfocused === filters ? null : loadReport(get, set)]);
}

async function hideComparison(get: () => Store, set: SetState, navReplace = false) {
  const comparison = get().comparison;
  if (!comparison) return;
  dropPendingComparison();
  set({ comparison: null, focusRequest: 'fight', ...(navReplace ? { navReplace } : {}) });
  const { attribution, includeOverkill, deathCutoff } = get();
  const changed = comparison.reportAttribution !== attribution || comparison.reportIncludeOverkill !== includeOverkill || comparison.reportDeathCutoff !== deathCutoff;
  if (changed) await loadReport(get, set);
}

/** Writes what `load` brings for the pull or set load `request`, unless another load has started since. */
async function settleFightLoad(set: SetState, request: number, load: () => Promise<Partial<State>>) {
  try {
    const loaded = await load();
    if (request === fightRequest) set(loaded);
  } catch (err) {
    if (request === fightRequest) set({ error: t('error.loadFailed', { reason: String(err) }), fightError: String(err) });
  } finally {
    if (request === fightRequest) set({ fightLoading: false });
  }
}

/**
 * One pass over the set's pulls; it stops once `current()` no longer holds. Passes queue behind each
 * other, so the progress is the one of the pass reading, from its first report on.
 */
async function readSet(set: SetState, logId: string, pullSet: PullSet, commands: SetCommand[], current: () => boolean): Promise<unknown[]> {
  const pass = ++setPass;
  const stopShowing = () => {
    reading = null;
    set({ setProgress: null });
  };
  // A stale pass reads on to its next pull; its count must not stand in for the passes after it.
  if (reading && !reading.current()) stopShowing();
  try {
    return await api.pullSet(logId, pullSet.fights, commands, {
      onProgress: (setProgress) => {
        if (!current()) {
          if (reading?.pass === pass) stopShowing();
          return;
        }
        reading = { pass, current };
        set({ setProgress });
      },
      isStale: () => !current(),
    });
  } finally {
    if (reading?.pass === pass) stopShowing();
  }
}

async function readSetOverview(set: SetState, logId: string, pullSet: PullSet, filter: ReportFilter, current: () => boolean): Promise<Partial<State>> {
  setOverviewShown = filter;
  const [result] = await readSet(set, logId, pullSet, [{ command: 'quick_overview', args: { filter } }], current);
  const { overview, pulls } = result as SetOverview;
  return { overview, setPulls: pulls, overviewCutoff: filter.deathCutoff };
}

function setCacheOf(request: number): SetCache {
  if (setCache.fightRequest !== request) setCache = { fightRequest: request, results: new Map(), pending: new Map() };
  return setCache;
}

type ReportInput = Pick<State, 'view' | 'comparison' | 'tab' | 'details' | 'reportView' | 'auraKind' | 'filters' | 'scope' | 'grouping' | 'hideProcs'>;

/** The core's fact family of a tab: Buffs & Debuffs follows its toggle. */
const metricOf = (tab: FilterTab, auraKind: AuraKind) => (tab === 'buffs' ? auraKind : SIDES[tab].metric);

/** The tab's report, the focused player's overview or page where it shows, or the detail page on top of the stack for Damage Done and Healing. */
async function fetchReport(logId: string, fight: number, input: ReportInput, filter: ReportFilter): Promise<ReportData> {
  const { tab, details, auraKind, filters, scope, grouping, hideProcs } = input;
  const top: Detail | undefined = details[details.length - 1];
  const metric: Metric = tab === 'healing' ? 'healing' : 'damage';
  const focus = playerViewShown(input) ? focusedPlayer(input) : null;
  if (tab === 'overview' && focus !== null) return { tab: 'playerOverview', data: await api.playerOverview(logId, fight, focus, filter) };
  if (tab === 'damage' || tab === 'healing') {
    const page = pageScope(filters, tab);
    if (top?.kind === 'ability') return { tab: 'ability', data: await api.abilityDetail(logId, fight, top.player, top.spellId, top.pet, metric, filter, page) };
    if (top?.kind === 'target') return { tab: 'target', data: await api.targetDetail(logId, fight, top.name, filter, page) };
    if (focus !== null) return { tab: 'player', data: await api.playerDetail(logId, fight, focus, metric, filter, page) };
  }
  switch (tab) {
    case 'overview':
      return { tab, data: await api.quickOverview(logId, fight, filter) };
    case 'damage':
      return { tab, data: await api.damageDoneReport(logId, fight, filter) };
    case 'healing':
      return { tab, data: await api.healingReport(logId, fight, filter) };
    case 'taken':
      return { tab, data: await api.damageTakenReport(logId, fight, filter) };
    case 'deaths':
      return { tab, data: await api.deathsReport(logId, fight, filter, scope) };
    case 'casts':
      return { tab, data: await api.castsReport(logId, fight, filter, scope, groupOf(grouping, tab), hideProcs) };
    case 'buffs':
      return { tab, data: await api.aurasReport(logId, fight, filter, scope, auraKind, groupOf(grouping, tab)) };
    case 'interrupts':
      return { tab, data: await api.interruptsReport(logId, fight, filter, scope, groupOf(grouping, tab)) };
    case 'resources':
      return { tab, data: await api.resourcesReport(logId, fight, filter, scope) };
    case 'replay':
      throw new Error('The replay has no report');
  }
}

type ViewData = Pick<State, 'events' | 'timeline'>;

/** A failed request leaves no view data: the last payload belongs to another filter or window. */
const NO_VIEW_DATA: ViewData = { events: null, timeline: null };

/** The window the newest view request asks the timeline for; `null` when it asks for none. */
let pendingTimeline: TimeRange | null = null;
/** The core's widest window that lists log lines, as the last timeline carried it; `null` before any. */
let listedWindowMs: number | null = null;
/** The Events page the last view request named; `undefined` when it read the tab's offset. */
let lastPage: EventsPageRequest | undefined;

/** The shown tab's timeline window or Events page; neither for a table. */
async function fetchView(logId: string, fight: number, state: State, filter: ReportFilter, page?: EventsPageRequest): Promise<ViewData> {
  const { tab, details, reportView, scope, auraKind, lanes, viewToggles, hideProcs, eventsOffset, zoom, range, overview } = state;
  const shown = effectiveView(tab, details.length > 0, reportView);
  pendingTimeline = null;
  if (shown === 'table' || !isFilterTab(tab) || !overview) return { events: null, timeline: null };
  const metric = metricOf(tab, auraKind);
  const options = { ...viewToggles, hideProcs };
  if (shown === 'events') {
    const request = page ?? { kind: 'from', offset: eventsOffset[tab] ?? 0, limit: EVENTS_PAGE_ROWS };
    return { events: await api.events(logId, fight, filter, scope, metric, options, request), timeline: null };
  }
  const whole = rangeWindow(range, analysedEndMs(overview));
  const window = requestWindow(shownWindow(zoom, whole), whole);
  pendingTimeline = window;
  const timeline = await api.timeline(logId, fight, filter, scope, metric, lanesOf(lanes, tab), options, window);
  listedWindowMs = timeline.listedWindowMs;
  return { events: null, timeline };
}

/** How much of the timeline's shown window `timeline` holds, in ms. */
function shownMs(timeline: Timeline | null, state: State): number {
  if (!timeline || !state.overview) return 0;
  const shown = shownWindow(state.zoom, rangeWindow(state.range, analysedEndMs(state.overview)));
  return Math.max(0, Math.min(timeline.endMs, shown.endMs) - Math.max(timeline.startMs, shown.startMs));
}

/**
 * Loads only the view payload; only the newest request may write it, except that a superseded timeline of the same query
 * (`windowOnly`: only the window moved) is shown while it holds more of the shown window than the timeline on screen and is newer.
 * A page at a time sets the tab's offset.
 */
async function loadView(get: () => State & Actions, set: SetState, page?: EventsPageRequest, windowOnly = false) {
  const { log, view } = get();
  if (!log || view.kind !== 'fight') return;
  const request = ++viewRequest;
  if (!windowOnly) viewQuery += 1;
  const query = viewQuery;
  lastPage = page;
  set({ viewLoading: true, viewError: null });
  try {
    const next = await fetchView(log.id, view.fightIndex, get(), reportFilter(get()), page);
    if (request !== viewRequest) {
      const better = next.timeline && query === viewQuery && request > shownTimelineRequest && shownMs(next.timeline, get()) > shownMs(get().timeline, get());
      if (better) {
        shownTimelineRequest = request;
        set({ timeline: next.timeline });
      }
      return;
    }
    shownTimelineRequest = request;
    const { tab, eventsOffset } = get();
    set({ ...next, viewLoading: false, ...(next.events && isFilterTab(tab) ? { eventsOffset: { ...eventsOffset, [tab]: next.events.offset } } : {}) });
  } catch (err) {
    if (request === viewRequest) {
      shownTimelineRequest = request;
      set({ ...NO_VIEW_DATA, viewError: String(err), viewLoading: false });
    }
  }
}

const SET_REPORT_COMMANDS = {
  damage: 'damage_done_report',
  healing: 'healing_report',
  taken: 'damage_taken_report',
} as const satisfies Record<MetricTab, SetCommand['command']>;

function setTableCommands(state: State, filter: ReportFilter): SetCommand[] {
  const { tab, scope, grouping, auraKind, hideProcs } = state;
  switch (tab) {
    case 'damage':
    case 'healing':
    case 'taken':
      return [
        { command: SET_REPORT_COMMANDS[tab], args: { filter } },
        { command: 'breakdown_report', args: { filter, scope, metric: SIDES[tab].metric, group: groupOf(grouping, tab) } },
      ];
    case 'deaths':
      return [{ command: 'deaths_report', args: { filter, scope } }];
    case 'casts':
      return [{ command: 'casts_report', args: { filter, scope, group: groupOf(grouping, tab), hideProcs } }];
    case 'buffs':
      return [{ command: 'auras_report', args: { filter, scope, kind: auraKind, group: groupOf(grouping, tab) } }];
    case 'interrupts':
      return [{ command: 'interrupts_report', args: { filter, scope, group: groupOf(grouping, tab) } }];
    default:
      return [];
  }
}

/**
 * Loads the set's table tab with its breakdown and, once the overkill mode or the cutoff changed, the overview too, in one pass
 * over its pulls; only the newest request may write the tab.
 */
async function loadSetReport(get: () => State & Actions, set: SetState, logId: string, pullSet: PullSet) {
  const { tab } = get();
  const request = ++reportRequest;
  const fight = fightRequest;
  const filter = reportFilter(get());
  const withOverview = setOverviewShown === null || !sameOverviewOptions(setOverviewShown, filter);
  const table = setTableCommands(get(), filter);
  const tableKey = JSON.stringify(table);
  const cache = setCacheOf(fight);
  const cached = table.length > 0 ? cache.results.get(tableKey) : undefined;
  const toRead = cached ? [] : table;
  if (cached) set({ report: { tab, data: cached[0] } as ReportData, breakdown: (cached[1] as Breakdown | undefined) ?? null, reportLoading: false, reportError: null, rangeKpis: null });
  else if (table.length > 0) set({ reportLoading: true, reportError: null, rangeKpis: null });
  else set({ report: null, breakdown: null, reportError: null, reportLoading: false });
  if (!withOverview && toRead.length === 0) return;
  const commands: SetCommand[] = withOverview ? [{ command: 'quick_overview', args: { filter } }, ...toRead] : toRead;
  try {
    const results = await readSet(set, logId, pullSet, commands, () => request === reportRequest);
    if (withOverview) {
      const { overview, pulls } = results.shift() as SetOverview;
      // A pass that read on after a newer change holds the other options.
      if (fight === fightRequest && sameOverviewOptions(get(), filter)) {
        setOverviewShown = filter;
        set({ overview, setPulls: pulls, overviewCutoff: filter.deathCutoff });
      }
    }
    if (toRead.length > 0) {
      cache.results.set(tableKey, results);
      const [data, breakdown] = results;
      if (request === reportRequest) set({ report: { tab, data } as ReportData, breakdown: (breakdown as Breakdown | undefined) ?? null });
    }
  } catch (err) {
    if (request !== reportRequest) return;
    if (toRead.length > 0) set({ reportError: String(err), breakdown: null, focusRequest: null });
    else set({ error: t('error.setLoadFailed', { reason: String(err) }) });
  } finally {
    if (toRead.length > 0 && request === reportRequest) set({ reportLoading: false });
  }
}

/** Loads the report of the current tab; only the newest request may write the result. */
async function loadReport(get: () => State & Actions, set: SetState) {
  const { log, view, tab, range, details, scope, grouping } = get();
  if (log && view.kind === 'set') return loadSetReport(get, set, log.id, view.set);
  if (!log || view.kind !== 'fight') return;
  const request = ++reportRequest;
  const viewToken = ++viewRequest;
  viewQuery += 1;
  lastPage = undefined;
  const focus = focusedPlayer(get());
  selectFocusInReplay(get, tab, focus);
  if ((tab === 'overview' && range === null && focus === null) || tab === 'replay') {
    // The whole-pull overview is already in `state.overview`; the replay bundle loads through `loadReplay`.
    set({ report: null, breakdown: null, reportError: null, reportLoading: false, viewError: null, viewLoading: false });
    return;
  }
  const filter = reportFilter(get());
  set({ reportLoading: true, reportError: null, viewError: null, viewLoading: true, rangeKpis: null });
  try {
    // Resources' header shows the Overview's figures; a failure only leaves it at "…".
    const rangeKpis =
      tab === 'resources' && range !== null ? api.quickOverview(log.id, view.fightIndex, filter).then((o) => o.kpis, () => null) : null;
    const metricTab = isMetricTab(tab) && details.length === 0 && !playerViewShown(get()) ? tab : null;
    const [tableResult, viewData] = await Promise.all([
      Promise.all([
        fetchReport(log.id, view.fightIndex, get(), filter),
        metricTab ? api.breakdownReport(log.id, view.fightIndex, filter, scope, SIDES[metricTab].metric, groupOf(grouping, metricTab)) : Promise.resolve(null),
      ]).then(
        (data) => ({ data }),
        (err: unknown) => ({ err }),
      ),
      fetchView(log.id, view.fightIndex, get(), filter).then(
        (data) => ({ data }),
        (err: unknown) => ({ error: String(err) }),
      ),
    ]);
    if (request === reportRequest && viewToken === viewRequest) {
      shownTimelineRequest = viewToken;
      set('data' in viewData ? { ...viewData.data, viewLoading: false } : { ...NO_VIEW_DATA, viewError: viewData.error, viewLoading: false });
    }
    if ('err' in tableResult) throw tableResult.err;
    const [report, breakdown] = tableResult.data;
    if (request === reportRequest) {
      // Pin the enemy that the empty "Enemies" entry resolved to, so range changes keep it.
      const shown = get().details;
      const last = shown[shown.length - 1];
      if (report.tab === 'target' && last?.kind === 'target' && last.name === '') {
        set({ report, breakdown, details: [...shown.slice(0, -1), { kind: 'target', name: report.data.name }], navReplace: true });
      } else if (report.tab === 'ability' && last?.kind === 'ability' && last.spellId === report.data.spellId && last.spellName !== report.data.spellName) {
        // Pin the ability's name: the pull overview knows only its own spells.
        set({ report, breakdown, details: [...shown.slice(0, -1), { ...last, spellName: report.data.spellName }], navReplace: true });
      } else {
        set({ report, breakdown });
      }
    }
    const kpis = await rangeKpis;
    if (kpis && request === reportRequest) set({ rangeKpis: kpis });
  } catch (err) {
    // A page that failed has no heading to focus; a later load must not inherit the request.
    if (request === reportRequest) set({ reportError: String(err), breakdown: null, focusRequest: null });
  } finally {
    if (request === reportRequest) set({ reportLoading: false });
    if (viewToken === viewRequest) set({ viewLoading: false });
  }
}

/**
 * The open pull's whole-pull overview, which the brush timeline draws; only the newest request for the pull may write.
 * A set reads its overview with its tab in `loadSetReport`. Resolves whether no other overview or pull load started since.
 */
async function reloadOverview(get: () => State & Actions, set: SetState): Promise<boolean> {
  const { log, view } = get();
  if (!log || view.kind !== 'fight') return false;
  const request = ++overviewRequest;
  const fight = fightRequest;
  const current = () => request === overviewRequest && fight === fightRequest;
  const { deathCutoff } = get();
  try {
    const overview = await api.quickOverview(log.id, view.fightIndex, reportFilter({ ...get(), range: null }));
    if (current()) set({ overview, overviewCutoff: deathCutoff });
  } catch (err) {
    if (current()) set({ error: t('error.loadFailed', { reason: String(err) }) });
  }
  return current();
}

/** Keeps the range and zoom inside the shown overview's analysed end, as `setDeathCutoff` describes. */
function fitToAnalysedEnd(get: () => State, set: SetState) {
  const { range, zoom, overview } = get();
  if (!overview) return;
  const end = analysedEndMs(overview);
  const fitted = range === null || range.endMs <= end ? range : (rangeInPull(range, end) ?? null);
  set({ range: fitted, zoom: zoom !== null && covers(rangeWindow(fitted, end), zoom) ? zoom : null });
}

/** Recalculates the open pull, its overview first, or the open set for changed options. */
async function reloadForOptions(get: () => State & Actions, set: SetState) {
  if (get().view.kind === 'set') return loadReport(get, set);
  if (!(await reloadOverview(get, set))) return;
  fitToAnalysedEnd(get, set);
  if (get().comparison) await loadComparison(get, set);
  else await loadReport(get, set);
}

/** Loads the open comparison in the current Aug mode; only the newest request may write. */
async function loadComparison(get: () => State & Actions, set: SetState) {
  const { log, comparison, attribution, includeOverkill } = get();
  if (!log || !comparison) return;
  const request = ++comparisonRequest;
  // The shown comparison stays until the new Aug mode is calculated.
  set({ comparison: { ...comparison, loading: true, error: null } });
  const update = (partial: Partial<ComparisonState>) => {
    const current = get().comparison;
    if (request === comparisonRequest && current) set({ comparison: { ...current, ...partial } });
  };
  try {
    update({ data: await api.comparePulls(log.id, comparison.a, comparison.b, attribution, includeOverkill, sentDeathCutoff(get())) });
  } catch (err) {
    update({ data: null, error: String(err) });
  } finally {
    update({ loading: false });
  }
}

/** Detail pages live on Damage Done or Healing. */
function reportTab(tab: FightTab): FightTab {
  return tab === 'healing' ? 'healing' : 'damage';
}

/** The tab to return to when a detail page opens on top of the current stack. */
function originFor(state: State): FightTab | null {
  if (state.details.length > 0) return state.detailOrigin;
  return state.tab === 'damage' || state.tab === 'healing' ? null : state.tab;
}

interface FollowLoop {
  logId: string;
  timer: ReturnType<typeof setInterval>;
  busy: boolean;
  /** The last growth, or the start: a restart may have dropped a refresh whose growth is still to settle. */
  grewAt: number;
  settled: boolean;
  failedInARow: number;
}
let following: FollowLoop | null = null;

function stopFollowing() {
  if (following) clearInterval(following.timer);
  following = null;
}

/** Follows the shown log while the option is on and the log can be read again; stops otherwise. */
function followShownLog(get: () => Store, set: SetState) {
  const { log, liveRefresh } = get();
  const canFollow = log !== null && api.canFollow(log.id);
  set({ canFollow });
  if (!liveRefresh || !canFollow) stopFollowing();
  else if (following?.logId !== log.id) {
    stopFollowing();
    const loop: FollowLoop = {
      logId: log.id,
      timer: setInterval(() => void followTick(get, set, loop), FOLLOW_TICK_MS),
      busy: false,
      grewAt: Date.now(),
      settled: false,
      failedInARow: 0,
    };
    following = loop;
  }
}

async function followTick(get: () => Store, set: SetState, loop: FollowLoop) {
  if (loop.busy) return;
  loop.busy = true;
  const settleAll = !loop.settled && Date.now() - loop.grewAt >= SETTLE_AFTER_MS;
  try {
    const grown = await api.followLog(loop.logId, settleAll);
    if (following !== loop) return;
    loop.failedInARow = 0;
    if (settleAll) loop.settled = true;
    if (grown === null) {
      if (!api.canFollow(loop.logId)) {
        stopFollowing();
        set({ canFollow: false });
      }
      return;
    }
    // A settling refresh returns the log even when it did not grow.
    if (!settleAll) {
      loop.grewAt = Date.now();
      loop.settled = false;
    }
    showGrownLog(get, set, grown);
  } catch {
    // A read can fail once and work on the next tick; a log that stays unreadable (permission withdrawn) stops following, what is loaded stays.
    if (following !== loop || ++loop.failedInARow < MAX_FAILED_REFRESHES) return;
    stopFollowing();
    set({ canFollow: false });
  } finally {
    loop.busy = false;
  }
}

function showGrownLog(get: () => Store, set: SetState, grown: LogView) {
  const { log, view, hideAborted, comparison } = get();
  if (!log || sameLogButSize(log, grown)) return;
  const update = followUpdate(log.fights, grown.fights, view, hideAborted, comparison !== null);
  set({ log: grown });
  if (update.jumpTo !== null) void followToFight(get, set, update.jumpTo);
  else if (update.reload && view.kind === 'fight') void rereadShownFight(get, set, view.fightIndex);
  else if (update.set) void followSet(get, set, update.set);
  else if (update.shownVanished) showPullList(set, get, true);
}

/** The size grows on every tick; a new `log` for it alone would re-render the open pull each time. */
function sameLogButSize(shown: LogView, grown: LogView): boolean {
  return JSON.stringify({ ...shown, sizeBytes: grown.sizeBytes }) === JSON.stringify(grown);
}

/** Moves on to a new pull like `openFight`, but keeps the tab, the report view, the death cutoff and the focus where the pull offers them. */
async function followToFight(get: () => Store, set: SetState, fightIndex: number) {
  const { log } = get();
  if (!log) return;
  const liveNotice = liveNoticeOf(log.fights, fightIndex);
  const from = shownRoster(get());
  const request = startFightLoad(set, get, { kind: 'fight', fightIndex }, 'live');
  const current = () => request === fightRequest;
  set({ liveNotice });
  await settleFightLoad(set, request, async () => {
    const { overview, filter, focusMoved } = await loadMovedPull(get, log.id, fightIndex, from, current);
    return { overview, overviewCutoff: filter.deathCutoff, ...focusMoved };
  });
  if (current() && get().overview) await loadReport(get, set);
}

/** Reads the shown run again as the log grew, leaving tab, range, filters and detail pages where they are. */
async function rereadShownFight(get: () => Store, set: SetState, fightIndex: number) {
  const { log } = get();
  if (!log) return;
  const request = fightRequest;
  const filter = reportFilter({ ...get(), range: null });
  try {
    const overview = await api.quickOverview(log.id, fightIndex, filter);
    if (request !== fightRequest) return;
    set({ overview, overviewCutoff: filter.deathCutoff });
    await loadReport(get, set);
  } catch {
    // The next arriving pull reads it again; what is shown stays.
  }
}

/** Shows the open set with its changed pulls; its figures are read again, overview included. */
async function followSet(get: () => Store, set: SetState, grown: PullSet) {
  set({ view: { kind: 'set', set: grown }, navReplace: true });
  setOverviewShown = null;
  setCache = { fightRequest, results: new Map(), pending: new Map() };
  await loadReport(get, set);
}

// Many actions move the tab; deriving the scope on every write, the store's setState included, keeps it from going stale.
function derivingScope(actions: (set: SetState, get: () => Store) => Store): StateCreator<Store> {
  return (_set, get, store) => {
    const setState = store.setState;
    store.setState = ((partial: Partial<Store> | ((state: Store) => Partial<Store>), replace?: boolean) =>
      setState((state) => {
        const next = { ...(replace ? {} : state), ...(typeof partial === 'function' ? partial(state) : partial) } as Store;
        return { ...next, scope: derivedScope(next) };
      }, true)) as typeof store.setState;
    return actions((partial) => store.setState(partial), get);
  };
}

export const useApp = create<Store>()(derivingScope((set, get) => ({
  ...initialState(),

  async refreshRecent() {
    const request = ++recentRequest;
    try {
      const recent = await api.recentLogs();
      if (request < shownRecentRequest) return;
      shownRecentRequest = request;
      set({ recent });
    } catch {
      // Without a browser database (private windows, tests) there is no recent list.
    }
  },

  async openLog(chosen) {
    const request = ++logRequest;
    const file = chosen.name;
    set({ opening: { file, bytesRead: 0, totalBytes: null }, error: null });
    let replacing = false;
    const show = (log: LogView | null) => {
      dropPendingFight();
      dropPendingReports(set);
      dropPendingComparison();
      dropReplay(set, get);
      set({ log, view: { kind: 'start' }, overview: null, setPulls: null, setProgress: null, reportLoading: false, fightLoading: false, fightError: null, comparison: null, liveNotice: null });
      followShownLog(get, set);
    };
    try {
      const source = await chosen.open();
      replacing = true;
      stopFollowing();
      const log = await api.openLog(source, (bytesRead, totalBytes) => {
        if (request === logRequest) set({ opening: { file, bytesRead, totalBytes } });
      });
      if (request === logRequest) show(log);
    } catch (err) {
      if (request !== logRequest) return;
      // Once reading started, the engine no longer holds the log on screen.
      if (replacing) show(null);
      set({ error: t('error.openFailed', { file, reason: String(err) }) });
    } finally {
      if (request === logRequest) set({ opening: null });
      await get().refreshRecent();
    }
  },

  async openRecent(entry) {
    await get().openLog({ name: entry.fileName, open: () => api.reopenRecent(entry.id) });
  },

  async removeRecent(entry) {
    try {
      await api.removeRecent(entry.id);
    } catch (err) {
      set({ error: t('error.removeFailed', { file: entry.fileName, reason: String(err) }) });
    }
    await get().refreshRecent();
  },

  setHideAborted(hide) {
    writeFlag(HIDE_ABORTED_KEY, hide);
    set({ hideAborted: hide });
  },

  async setPerspective(perspective) {
    const { filters } = get();
    if (filters.perspective === perspective) return;
    set({ filters: seenFrom(filters, perspective), eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },
  async select(dimension, value) {
    const { filters, tab } = get();
    set({ filters: { ...filters, [roleOf(dimension, tab)]: value === null ? [] : [value] } as Filters, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },
  async showOnly(dimension, row) {
    const { filters, tab } = get();
    const pets = row.pets.length > 0 ? { [roleOf('source', tab)]: row.pets } : {};
    set({ filters: { ...filters, [roleOf(dimension, tab)]: [rowValue(row.key)], ...pets } as Filters, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },
  async clearFilters() {
    set({ filters: { ...EMPTY_FILTERS, perspective: get().filters.perspective }, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },
  async clearPageFilter(dimensions) {
    const { filters, tab } = get();
    const cleared = Object.fromEntries(dimensions.map((d) => [roleOf(viewDimension(d, filters.perspective), tab), []]));
    set({ filters: { ...filters, ...cleared }, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },
  async setGrouping(dimension) {
    const { tab } = get();
    if (!isFilterTab(tab) || SIDES[tab].rows.length < 2 || groupOf(get().grouping, tab) === dimension) return;
    set({ grouping: { ...get().grouping, [tab]: dimension } });
    await loadReport(get, set);
  },
  async filterOptions(dimension, wanted = () => true) {
    const { log, view, tab, scope } = get();
    if (!log || view.kind === 'start' || !isFilterTab(tab)) return [];
    const filter = reportFilter(get());
    const metric = metricOf(tab, get().auraKind);
    if (view.kind === 'fight') return api.filterOptions(log.id, view.fightIndex, filter, scope, metric, dimension);
    const request = fightRequest;
    const current = () => request === fightRequest && wanted();
    const args = { filter, scope, metric, dimension };
    const cache = setCacheOf(request);
    const query = JSON.stringify({ options: args });
    const cached = cache.results.get(query);
    if (cached) return cached[0] as FilterOption[];
    let pending = cache.pending.get(query);
    if (pending) pending.wanters.add(wanted);
    else {
      const wanters = new Set([wanted]);
      const promise = api.pullSet(log.id, view.set.fights, [{ command: 'filter_options', args }], {
        isStale: () => request !== fightRequest || ![...wanters].some((still) => still()),
      });
      pending = { promise, wanters };
      cache.pending.set(query, pending);
      void promise
        .then(
          (results) => void cache.results.set(query, results),
          () => {},
        )
        .finally(() => cache.pending.delete(query));
    }
    try {
      const [options] = (await pending.promise) as [FilterOption[]];
      return options;
    } catch (err) {
      if (!current()) return [];
      throw err;
    }
  },

  async openFight(fightIndex) {
    const log = get().log;
    if (!log) return;
    const request = startFightLoad(set, get, { kind: 'fight', fightIndex });
    await settleFightLoad(set, request, async () => ({ overview: await api.quickOverview(log.id, fightIndex, reportFilter(get())) }));
  },

  async openSet(chosen) {
    const log = get().log;
    if (!log) return;
    const request = startFightLoad(set, get, { kind: 'set', set: chosen });
    await settleFightLoad(set, request, () => readSetOverview(set, log.id, chosen, reportFilter(get()), () => request === fightRequest));
  },

  async switchTo(view) {
    const { log, view: shown, fightLoading } = get();
    if (!log || sameView(view, shown)) return;
    const from = shownRoster(get());
    // A switched pull still loading has not corrected its step yet: this one takes its place.
    const request = startFightLoad(set, get, view, 'page', fightLoading && switchRequest === fightRequest ? { navReplace: true } : {});
    switchRequest = request;
    const current = () => request === fightRequest;
    if (view.kind === 'set') {
      await settleFightLoad(set, request, () => readSetOverview(set, log.id, view.set, reportFilter(get()), current));
    } else {
      await settleFightLoad(set, request, async () => {
        const { overview, filter, focusMoved } = await loadMovedPull(get, log.id, view.fightIndex, from, current);
        const { details } = get();
        const carried = carriedDetails(details, from, overview.players);
        const detailsMoved = JSON.stringify(carried) !== JSON.stringify(details);
        const pages = carried.length > 0 ? { details: carried } : tabPage(get());
        return { overview, overviewCutoff: filter.deathCutoff, ...(detailsMoved ? { ...pages, navReplace: true } : {}), ...focusMoved };
      });
    }
    if (!current() || !get().overview) return;
    await loadReport(get, set);
    const top = get().details.at(-1);
    // The engine's answer for a pull without that enemy (reports.rs): the tab shows instead; other errors stay.
    if (current() && top?.kind === 'target' && get().reportError?.includes(`No enemy named ${top.name} in this pull`)) {
      set({ ...tabPage(get()), reportError: null, navReplace: true });
      await loadReport(get, set);
    }
  },

  async restoreNav(nav) {
    const restore = ++navRequest;
    const { log, view, comparison } = get();
    if (!log || nav.logId !== log.id || nav.view.kind === 'start') {
      showPullList(set, get, true);
      return;
    }
    const page = { tab: nav.tab, details: nav.details, detailOrigin: nav.detailOrigin, navReplace: true };
    const focusRequest: FocusTarget = nav.details.length > 0 ? 'page' : 'tab';
    if (!sameView(nav.view, view)) {
      const shown = nav.view;
      detailRoster = null;
      const target = { log, view: shown };
      const kept = { reportView: shown.kind === 'set' ? 'table' : nav.reportView, deathCutoff: cutoffOffered(target) ? nav.deathCutoff : null } as const;
      const request = startFightLoad(set, get, shown, 'page', { ...page, ...kept, filters: withFocus(EMPTY_FILTERS, nav.focus), focusRequest: nav.details.length > 0 ? 'page' : 'fight' });
      const current = () => request === fightRequest;
      await settleFightLoad(set, request, async () =>
        shown.kind === 'set'
          ? readSetOverview(set, log.id, shown.set, reportFilter(get()), current)
          : { overview: await api.quickOverview(log.id, shown.fightIndex, reportFilter(get())) },
      );
      if (!current() || !get().overview) return;
    } else {
      if (comparison && !nav.comparison) await hideComparison(get, set, true);
      if (restore !== navRequest) return;
      set({ ...page, filters: withFocus(get().filters, nav.focus), report: null, breakdown: null, events: null, timeline: null, reportError: null, focusRequest });
    }
    const opensComparison = nav.comparison !== null && JSON.stringify(navOf(get()).comparison) !== JSON.stringify(nav.comparison);
    // The pull's page loads under the comparison too: closing it shows that page.
    const pageLoad = loadReport(get, set);
    if (nav.comparison && opensComparison) {
      const { view: shown } = get();
      const other = shown.kind === 'fight' && shown.fightIndex === nav.comparison.a ? nav.comparison.b : nav.comparison.a;
      await showComparison(get, set, other, true);
    }
    await pageLoad;
  },

  backToPulls() {
    showPullList(set, get);
  },

  cancelSet() {
    if (get().overview === null) {
      get().backToPulls();
      return;
    }
    dropPendingReports(set);
    // The stopped pass may have been re-reading the overview for a new overkill mode or cutoff: the options go back with it.
    const shown = setOverviewShown;
    const reverted = shown !== null && !sameOverviewOptions(shown, get());
    if (reverted) writeFlag(INCLUDE_OVERKILL_KEY, shown.includeOverkill);
    set({
      tab: 'overview',
      report: null,
      breakdown: null,
      reportError: null,
      reportLoading: false,
      rangeKpis: null,
      focusRequest: 'tab',
      ...(reverted ? { includeOverkill: shown.includeOverkill, deathCutoff: shown.deathCutoff } : {}),
    });
  },

  dismissError() {
    set({ error: null });
  },

  showError(message) {
    set({ error: message });
  },

  async setTab(chosen, focus = null) {
    const { details, tab: current, view } = get();
    const offered = tabOffered(get(), chosen);
    if (!offered && view.kind === 'set') return;
    const tab = offered ? chosen : 'overview';
    const keep = tab === 'damage' || tab === 'healing';
    const top = details[details.length - 1];
    // An ability page belongs to one metric; switching the metric shows its player instead.
    const kept = !keep ? [] : top?.kind === 'ability' && tab !== current ? details.slice(0, -1) : details;
    set({ tab, report: null, breakdown: null, events: null, timeline: null, reportError: null, details: kept, focusDeath: null, detailOrigin: null, focusRequest: focus });
    await loadReport(get, set);
  },

  async focusPlayer(player) {
    const state = get();
    if (!focusOffered(state)) return;
    const filters = withFocus(state.filters, player);
    if (filters === state.filters && state.details.length === 0) return;
    set({
      filters,
      details: [],
      detailOrigin: null,
      eventsOffset: {},
      focusDeath: state.focusDeath?.player === player ? state.focusDeath : null,
      report: null, breakdown: null,
      reportError: null,
      // Showing all players again leaves keyboard focus on the control that asked for it.
      focusRequest: player === null ? null : 'page',
    });
    await loadReport(get, set);
  },

  async openAbility(spellId, pet) {
    const { details } = get();
    const player = focusedPlayer(get());
    if (player === null) return;
    set({ details: [...details, { kind: 'ability', player, spellId, pet }], report: null, breakdown: null, reportError: null, focusRequest: 'page' });
    await loadReport(get, set);
  },

  async openTarget(name) {
    const state = get();
    if (state.view.kind === 'set') return;
    const details = state.details;
    const below = details[details.length - 1]?.kind === 'target' ? details.slice(0, -1) : details;
    set({
      tab: reportTab(state.tab),
      details: [...below, { kind: 'target', name }],
      detailOrigin: originFor(state),
      report: null, breakdown: null,
      reportError: null,
      focusRequest: 'page',
    });
    await loadReport(get, set);
  },

  async openDeathRecap(player, t) {
    if (get().view.kind === 'set') return;
    // A navigation to one death: show that player's deaths, whatever the page was filtered to.
    set({ tab: 'deaths', filters: withFocus(EMPTY_FILTERS, player), details: [], detailOrigin: null, focusDeath: { player, t, fight: null }, report: null, breakdown: null, reportError: null, focusRequest: 'page' });
    await loadReport(get, set);
  },

  selectDeath(player, t, fight = null) {
    set({ focusDeath: { player, t, fight } });
  },

  async openAbilityOf(player, spellId, tab) {
    const state = get();
    if (!focusOffered(state)) return;
    // For the focused player Back walks back to where the link was; a newly focused one's Back shows the player's page of `tab`.
    const focused = focusedPlayer(state) === player;
    set({
      tab,
      filters: withFocus(state.filters, player),
      details: [...(focused ? state.details : []), { kind: 'ability', player, spellId, pet: null }],
      detailOrigin: focused ? originFor(state) : null,
      eventsOffset: {},
      focusDeath: null,
      report: null, breakdown: null,
      reportError: null,
      focusRequest: 'page',
    });
    await loadReport(get, set);
  },

  async back() {
    const { details, detailOrigin, tab } = get();
    const rest = details.slice(0, -1);
    // The stack empties: return to the tab it was opened from.
    const home = rest.length === 0 ? detailOrigin : null;
    set({
      details: rest,
      tab: home ?? tab,
      detailOrigin: home === null ? detailOrigin : null,
      report: null, breakdown: null,
      reportError: null,
      focusRequest: rest.length > 0 ? 'page' : 'tab',
    });
    await loadReport(get, set);
  },

  async showDetailAt(depth) {
    const { details } = get();
    // Only a lower page: the top one is already shown.
    if (depth < 0 || depth >= details.length - 1) return;
    set({ details: details.slice(0, depth + 1), report: null, breakdown: null, reportError: null, focusRequest: 'page' });
    await loadReport(get, set);
  },

  async closeDetail() {
    set({ ...tabPage(get()), report: null, breakdown: null, reportError: null, focusRequest: 'tab' });
    await loadReport(get, set);
  },

  consumeFocus() {
    set({ focusRequest: null });
  },

  async openComparison(other) {
    await showComparison(get, set, other);
  },

  async closeComparison() {
    await hideComparison(get, set);
  },

  async setAttribution(attribution) {
    // Filter changes never move focus; drop a request that no heading has taken (also in setRange and setAuraKind).
    set({ attribution, eventsOffset: {}, focusRequest: null });
    // The Aug toggle on the comparison recalculates the comparison; Back recalculates the pull.
    if (get().comparison) await loadComparison(get, set);
    else await loadReport(get, set);
  },

  async setIncludeOverkill(include) {
    writeFlag(INCLUDE_OVERKILL_KEY, include);
    set({ includeOverkill: include, eventsOffset: {}, focusRequest: null });
    await reloadForOptions(get, set);
  },

  async setDeathCutoff(deathCutoff) {
    if (get().deathCutoff === deathCutoff) return;
    set({ deathCutoff, eventsOffset: {}, focusRequest: null });
    await reloadForOptions(get, set);
  },

  async setRange(range) {
    const { zoom, overview, view } = get();
    if (view.kind === 'set') return;
    const inside = zoom !== null && overview !== null && covers(rangeWindow(range, analysedEndMs(overview)), zoom);
    set({ range, zoom: inside ? zoom : null, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },

  async setAuraKind(kind) {
    // Keep the shown report while the other kind loads, so the tab keeps its filter and focus.
    set({ auraKind: kind, eventsOffset: {}, focusRequest: null });
    await loadReport(get, set);
  },

  async setHideProcs(hide) {
    writeFlag(HIDE_PROCS_KEY, hide);
    set({ hideProcs: hide, eventsOffset: {} });
    if (get().tab === 'casts') await loadReport(get, set);
  },

  async setReportView(reportView) {
    const { view, reportView: current } = get();
    if (current === reportView || (view.kind === 'set' && reportView !== 'table')) return;
    const playerShown = playerViewShown(get());
    set({ reportView, focusRequest: null });
    if (playerViewShown(get()) === playerShown) await loadView(get, set);
    else {
      set({ report: null, breakdown: null, reportError: null });
      await loadReport(get, set);
    }
  },

  setZoom(zoom) {
    const current = get().zoom;
    if (zoom && current && sameWindow(zoom, current)) return;
    set({ zoom });
  },

  async refreshTimeline() {
    const { timeline, zoom, range, overview, viewLoading } = get();
    if (!overview) return;
    const whole = rangeWindow(range, analysedEndMs(overview));
    const shown = shownWindow(zoom, whole);
    // A wide window lists no log lines; zooming in asks again once the request is narrow enough to list them.
    const limit = timeline?.listedWindowMs ?? listedWindowMs;
    const lists = (span: number) => limit === null || span <= limit;
    const serves = (loaded: TimeRange, linesListed: boolean) => covers(loaded, shown) && (linesListed || !lists(windowSpan(requestWindow(shown, whole))));
    // While a request is out, only its window counts: the loaded timeline is about to be replaced.
    if (viewLoading) {
      if (pendingTimeline && serves(pendingTimeline, lists(windowSpan(pendingTimeline)))) return;
    } else if (timeline && serves({ startMs: timeline.startMs, endMs: timeline.endMs }, timeline.linesListed)) {
      return;
    }
    await loadView(get, set, undefined, true);
  },

  async setLanes(dimension) {
    const { tab, lanes } = get();
    if (!isFilterTab(tab) || lanesOf(lanes, tab) === dimension) return;
    set({ lanes: { ...lanes, [tab]: dimension } });
    await loadView(get, set);
  },

  async setViewToggle(toggle, on) {
    set({ viewToggles: { ...get().viewToggles, [toggle]: on }, eventsOffset: {} });
    await loadView(get, set);
  },

  setEventsLayout(eventsLayout) {
    set({ eventsLayout });
  },

  async showEventsPage(offset) {
    const { tab, eventsOffset } = get();
    if (!isFilterTab(tab)) return;
    set({ eventsOffset: { ...eventsOffset, [tab]: offset } });
    await loadView(get, set);
  },

  async showEventsAt(t) {
    set({ reportView: 'events', focusRequest: null });
    await loadView(get, set, { kind: 'at', t, limit: EVENTS_PAGE_ROWS });
  },

  async retryView() {
    await loadView(get, set, lastPage);
  },

  setTheme(theme) {
    storeTheme(theme);
    set({ theme });
  },

  setThemeMode(mode) {
    storeThemeMode(mode);
    set({ themeMode: mode });
  },

  setUiSize(percent) {
    const uiSize = normalizeUiSize(percent);
    storeUiSize(uiSize);
    set({ uiSize });
  },

  selectCastsRow(key) {
    set({ castsRow: key });
  },

  setCastsSort(sort) {
    set({ castsSort: sort });
  },

  setColorByTarget(on) {
    writeFlag(COLOR_BY_TARGET_KEY, on);
    set({ colorByTarget: on });
  },

  setShowAugDelta(show) {
    writeFlag(AUG_DELTA_KEY, show);
    set({ showAugDelta: show });
  },

  setLiveRefresh(on) {
    writeFlag(LIVE_REFRESH_KEY, on);
    set({ liveRefresh: on });
    followShownLog(get, set);
  },

  dismissLiveNotice() {
    set({ liveNotice: null });
  },

  setUpdateCheck(on) {
    writeFlag(UPDATE_CHECK_KEY, on);
    set(on ? { updateCheck: true } : { updateCheck: false, availableUpdate: null });
  },

  checkForUpdate() {
    updateCheckRunning ??= (async () => {
      try {
        const update = await fetchUpdate(APP_VERSION);
        if (get().updateCheck) set({ availableUpdate: update });
      } catch {
        // Offline or rate-limited: what the last check found still holds, and the next one tries again.
      } finally {
        updateCheckRunning = null;
      }
    })();
    return updateCheckRunning;
  },

  dismissUpdate() {
    const update = get().availableUpdate;
    if (!update) return;
    writeStored(DISMISSED_UPDATE_KEY, update.version);
    set({ dismissedUpdate: update.version });
  },

  async openSettings() {
    set({ settingsOpen: true });
    await get().loadGameDataStatus();
  },

  closeSettings() {
    set({ settingsOpen: false });
  },

  async loadGameDataStatus() {
    set({ gameDataLoading: true });
    set({ gameData: await gameDataManifest(), gameDataLoading: false });
  },

  async loadReplay() {
    const { log, view, replayData } = get();
    if (!log || view.kind !== 'fight' || replayData) return;
    const key = replayKey(log.id, view.fightIndex);
    if (replayLoadingFor === key) return;
    replayLoadingFor = key;
    const request = replayRequest;
    set({ replayError: null });
    try {
      const data = await api.replay(log.id, view.fightIndex);
      if (request === replayRequest) set({ replayData: data });
    } catch (err) {
      if (request === replayRequest) set({ replayError: String(err) });
    } finally {
      if (request === replayRequest) replayLoadingFor = null;
    }
  },

  setReplayTime(ms) {
    const { startMs, endMs } = replayWindow(get());
    const time = Math.min(Math.max(ms, startMs), endMs);
    replayClock.seek(time);
    set({ replay: { ...get().replay, time } });
  },

  toggleReplayPlay() {
    const { replay } = get();
    if (replay.playing) {
      stopReplayTicker();
      replayClock.pause();
      set({ replay: { ...replay, playing: false, time: replayClock.now() } });
      return;
    }
    const { startMs, endMs } = replayWindow(get());
    if (replay.time >= endMs || replay.time < startMs) replayClock.seek(startMs);
    replayClock.setSpeed(replay.speed);
    replayClock.play();
    set({ replay: { ...replay, playing: true, time: replayClock.now() } });
    stopReplayTicker();
    replayTicker = setInterval(() => {
      const end = replayWindow(get()).endMs;
      const now = replayClock.now();
      if (now >= end) {
        stopReplayTicker();
        replayClock.pause();
        replayClock.seek(end);
        set({ replay: { ...get().replay, playing: false, time: end } });
      } else {
        set({ replay: { ...get().replay, time: now } });
      }
    }, REPLAY_TICK_MS);
  },

  setReplaySpeed(speed) {
    replayClock.setSpeed(speed);
    const replay = { ...get().replay, speed };
    set({ replay });
    writeReplayState(replay);
  },

  selectReplayUnit(id) {
    set({ replay: { ...get().replay, selected: id } });
  },

  setReplayLayer(layer, on) {
    const replay = { ...get().replay, layers: { ...get().replay.layers, [layer]: on } };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayFilter(filters) {
    const replay = { ...get().replay, filters: { ...get().replay.filters, ...filters } };
    set({ replay });
    writeReplayState(replay);
  },

  setReplaySplit(on) {
    const replay = { ...get().replay, split: on };
    set({ replay });
    writeReplayState(replay);
  },

  setReplaySplitWidth(splitWidth) {
    const replay = { ...get().replay, splitWidth };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayRangeOpen(rangeOpen) {
    const replay = { ...get().replay, rangeOpen };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayAllAuras(allAuras) {
    const replay = { ...get().replay, allAuras };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayMeter(meter) {
    const replay = { ...get().replay, meter: { ...get().replay.meter, ...meter } };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayView(view) {
    const replay = { ...get().replay, view };
    set({ replay });
    writeReplayState(replay);
  },

  setReplayFollow(follow) {
    set({ replay: { ...get().replay, follow } });
  },

  openReplayAt(ms) {
    if (!replayOffered(get())) return;
    if (!replaySplitShown(get())) {
      void get().setTab('replay');
      void get().loadReplay();
    }
    get().setReplayTime(ms);
  },
})));

useApp.subscribe((state, previous) => {
  if (state.log !== previous.log) setCurrentLog(state.log);
});
