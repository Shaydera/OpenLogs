import { type Engine, workerEngine } from '../engine/engine';
import { channelSpellsJson, dungeonsJson, spellClassesJson, talentTreesJson } from '../gameData';
import { t } from '../i18n/i18n';
import { browserDatabase, type Database } from './db';
import { fileGone, fileMissing, type LogSource, reopenHandle } from './logSource';
import type { DataGame } from './types';
import { type RecentRecord, recentRecords, rememberLog } from './recent';
import type {
  Attribution,
  AuraKind,
  AurasReport,
  InterruptsReport,
  ResourcesReport,
  CastsReport,
  DeathsReport,
  ReplayData,
  AbilityDetail,
  Breakdown,
  Dimension,
  FilterOption,
  Scope,
  ScopeMetric,
  DamageReport,
  DamageTakenReport,
  HealingReport,
  LogView,
  MeterCategory,
  MeterData,
  Metric,
  PlayerDetail,
  PlayerOverview,
  SetupTable,
  PullComparison,
  QuickOverview,
  SetCommand,
  SetProgress,
  RecentLog,
  TargetDetail,
  ReportFilter,
  EventsPage,
  EventsPageRequest,
  Timeline,
  ViewOptions,
} from './types';

const CHUNK_BYTES = 8 << 20;
/** Logs whose index is kept, so they open again without being read. */
const MAX_STORED_INDEXES = 20;
const FOLLOW_STORE_INTERVAL_MS = 60_000;

interface StoredIndex {
  key: string;
  json: string;
}

/** When a stored index was last used; kept apart so choosing what to evict reads no index. */
interface IndexUse {
  key: string;
  usedAtUnixMs: number;
}

export interface ClientDeps {
  engine: () => Engine;
  dungeons: () => Promise<string | null>;
  channelSpells: (game: DataGame) => Promise<string | null>;
  spellClasses: (game: DataGame) => Promise<string | null>;
  talentTrees: (game: DataGame) => Promise<string | null>;
  db: Database;
  now: () => number;
}

/** Losing the cache or the recent list must not fail opening a log. */
async function quietly<T>(task: () => Promise<T>): Promise<T | undefined> {
  try {
    return await task();
  } catch {
    return undefined;
  }
}

/** The next chunk from `offset`, which may come back shorter than asked; an empty one would never reach the end. */
async function readSome(source: LogSource, offset: number): Promise<Uint8Array> {
  const bytes = await source.read(offset, Math.min(CHUNK_BYTES, source.size - offset));
  if (bytes.length === 0) throw 'The log ended before its listed size. Open it again.';
  return bytes;
}

export class SetCancelled extends Error {}

export function createClient({ engine: getEngine, dungeons, channelSpells, spellClasses, talentTrees, db, now }: ClientDeps) {
  let current: {
    source: LogSource;
    /** The `openLog` call that opened it; a later one supersedes it. */
    open: number;
    engineRestarts: number;
    followedBytes: number;
    followed: boolean;
    storedKey: string;
    lastStoredAtMs: number | null;
    forgotten: boolean;
  } | null = null;
  const openings = new Set<{ logId: string; forgotten: boolean }>();
  /** `dungeons`, or a spell table and its game such as `spellClasses:forever`. */
  const gameDataLoaded = new Set<string>();
  let latestOpen = 0;
  let queue: Promise<unknown> = Promise.resolve();

  /** One engine operation at a time: a report must not load pulls while another log opens. */
  function serial<T>(task: () => Promise<T>): Promise<T> {
    const run = queue.then(task, task);
    queue = run.catch(() => undefined);
    return run;
  }

  const indexKey = async (engine: Engine, source: LogSource) =>
    `${source.id}|${source.size}|${source.lastModified}|${await engine.indexFormatVersion()}`;
  /** A file name may itself contain '|', so the log id is everything before the last three fields. */
  const isIndexOf = (key: string, logId: string) => key.split('|').slice(0, -3).join('|') === logId;

  const useIndex = (key: string) => db.put('indexes-used', { key, usedAtUnixMs: now() } satisfies IndexUse);

  async function dropIndex(key: string) {
    await db.delete('indexes', key);
    await db.delete('indexes-used', key);
  }

  /**
   * The open or opening log stays open, but its later writes must not bring the entry back.
   * Keeps the stored index: a file that seems gone may only be unreachable for now, such as on an unmounted drive.
   */
  async function unlist(logId: string) {
    if (current?.source.id === logId) current.forgotten = true;
    for (const pending of openings) if (pending.logId === logId) pending.forgotten = true;
    await db.delete('recent', logId);
  }

  async function forgetLog(logId: string) {
    await unlist(logId);
    for (const { key } of await db.all<IndexUse>('indexes-used')) {
      if (isIndexOf(key, logId)) await dropIndex(key);
    }
  }

  /** Evicts first, so a full quota does not keep the newest index out. */
  async function storeIndex(key: string, json: string) {
    const uses = await db.all<IndexUse>('indexes-used');
    uses.sort((a, b) => b.usedAtUnixMs - a.usedAtUnixMs);
    for (const stale of uses.slice(MAX_STORED_INDEXES - 1)) await dropIndex(stale.key);
    await db.put('indexes', { key, json } satisfies StoredIndex);
    await useIndex(key);
  }

  /** Without game data, logs still open: run results and channels then come from the log alone. */
  async function loadTable(table: string, load: () => Promise<string | null>, give: (json: string) => Promise<void>) {
    if (gameDataLoaded.has(table)) return;
    const json = await load().catch(() => null);
    if (json === null) return;
    // A table the engine rejects is asked for again with the next log; this one opens without it.
    if (await give(json).then(() => true, () => false)) gameDataLoaded.add(table);
  }

  async function loadSpellTables(engine: Engine, game: DataGame) {
    await loadTable(`channelSpells:${game}`, () => channelSpells(game), (json) => engine.setChannelSpells(json, game));
    await loadTable(`spellClasses:${game}`, () => spellClasses(game), (json) => engine.setSpellClasses(json, game));
    await loadTable(`talentTrees:${game}`, () => talentTrees(game), (json) => engine.setTalentTrees(json, game));
  }

  async function index(
    source: LogSource,
    onProgress: (bytesRead: number, totalBytes: number) => void,
    superseded: () => boolean,
  ): Promise<{ view: LogView; key: string; followedBytes: number }> {
    const engine = getEngine();
    await loadTable('dungeons', dungeons, (json) => engine.setDungeons(json));
    const key = await indexKey(engine, source);
    const stored = await quietly(() => db.get<StoredIndex>('indexes', key));
    if (stored) {
      const view = await quietly(() => engine.restoreIndex(stored.json, source.id, source.name, source.size));
      if (view) {
        await quietly(() => useIndex(key));
        await loadSpellTables(engine, view.dataGame);
        return { view, key, followedBytes: 0 };
      }
    }
    await engine.beginIndex();
    let feeding: Promise<unknown> = Promise.resolve();
    for (let offset = 0; offset < source.size; ) {
      if (superseded()) throw 'Another log is being opened.';
      const bytes = await readSome(source, offset);
      await feeding;
      offset += bytes.length;
      onProgress(offset, source.size);
      feeding = engine.feed(bytes);
    }
    await feeding;
    const view = await engine.finishIndex(source.id, source.name, source.size);
    const json = await engine.indexJson();
    await quietly(() => storeIndex(key, json));
    await loadSpellTables(engine, view.dataGame);
    return { view, key, followedBytes: source.size };
  }

  /** Runs `command` once the pulls it needs are loaded from the open log. */
  function report<T>(logId: string, fights: number[], command: string, args: object): Promise<T> {
    return serial(async () => {
      const engine = getEngine();
      if (current && current.engineRestarts !== engine.restarts()) current = null;
      if (current?.source.id !== logId) throw 'This log is no longer open. Open it again.';
      const source = current.source;
      try {
        for (const fight of fights) {
          if (await engine.touchFight(fight)) continue;
          const [start, end] = await engine.fightRange(fight);
          const bytes = await source.read(start, Math.max(0, Math.min(end, source.size) - start));
          await engine.loadFight(bytes, start, fight);
        }
        return await engine.call<T>(command, args);
      } finally {
        if (current && current.engineRestarts !== engine.restarts()) current = null;
      }
    });
  }

  /** Reads the pulls one by one in set order, so the engine never holds more than one at a time; progress starts at 0 once the pass gets its turn. */
  function pullSet(
    logId: string,
    fights: number[],
    commands: SetCommand[],
    { onProgress, isStale }: { onProgress?: (progress: SetProgress) => void; isStale?: () => boolean } = {},
  ): Promise<unknown[]> {
    return serial(async () => {
      const engine = getEngine();
      if (current && current.engineRestarts !== engine.restarts()) current = null;
      if (current?.source.id !== logId) throw 'This log is no longer open. Open it again.';
      const source = current.source;
      if (isStale?.()) throw new SetCancelled();
      onProgress?.({ done: 0, total: fights.length });
      try {
        await engine.setBegin(fights, JSON.stringify(commands));
        for (const [done, fight] of fights.entries()) {
          if (isStale?.()) throw new SetCancelled();
          const [start, end] = await engine.fightRange(fight);
          const bytes = await source.read(start, Math.max(0, Math.min(end, source.size) - start));
          await engine.setFeed(bytes, start, fight);
          onProgress?.({ done: done + 1, total: fights.length });
        }
        return JSON.parse(await engine.setFinish());
      } finally {
        if (current && current.engineRestarts !== engine.restarts()) current = null;
      }
    });
  }

  /** A restored index leaves the engine's indexer empty, so its first growth feeds the log from byte 0. */
  function followLog(logId: string, settleAll: boolean): Promise<LogView | null> {
    return serial(async () => {
      const engine = getEngine();
      if (current && current.engineRestarts !== engine.restarts()) current = null;
      if (current?.source.id !== logId) return null;
      const log = current;
      const source = log.source;
      try {
        const grew = (await source.refresh?.()) ?? false;
        if (grew) log.followed = true;
        // A feed that failed left bytes behind, and `refresh` has already taken the new size.
        const behind = log.followedBytes < source.size;
        if (!grew && !(log.followed && (settleAll || behind))) return null;
        while (log.followedBytes < source.size) {
          if (log.open !== latestOpen) return null;
          log.followedBytes += await engine.feed(await readSome(source, log.followedBytes));
        }
        const view = await engine.refreshIndex(source.id, source.name, source.size, settleAll);
        // A log opened before its header was written learns its game only now.
        await loadSpellTables(engine, view.dataGame);
        await storeFollowed(engine, log, view, settleAll);
        return view;
      } finally {
        if (current && current.engineRestarts !== engine.restarts()) current = null;
      }
    });
  }

  /** Losing the stored index must not fail a refresh. A settling refresh, once per quiet period, always stores: no later write would. */
  function storeFollowed(engine: Engine, log: NonNullable<typeof current>, view: LogView, settled: boolean) {
    return quietly(async () => {
      if (log.forgotten) return;
      const at = now();
      if (!settled && log.lastStoredAtMs !== null && at - log.lastStoredAtMs < FOLLOW_STORE_INTERVAL_MS) return;
      const { source, storedKey } = log;
      const key = await indexKey(engine, source);
      await storeIndex(key, await engine.snapshotJson());
      log.lastStoredAtMs = at;
      log.storedKey = key;
      if (key !== storedKey) await dropIndex(storedKey);
      // Removed from the list while the index was being stored.
      if (log.forgotten) return dropIndex(key);
      await rememberLog(db, source, view, at);
    });
  }

  const pull =
    <T>(command: string) =>
    (logId: string, fightIndex: number, filter: ReportFilter) =>
      report<T>(logId, [fightIndex], command, { fightIndex, filter });

  return {
    followLog,
    canFollow: (logId: string) =>
      current?.source.id === logId && current.source.refresh !== undefined && current.engineRestarts === getEngine().restarts(),
    pullSet,
    /** A later call supersedes an open that is still reading; it fails without reading on. */
    openLog: (source: LogSource, onProgress: (bytesRead: number, totalBytes: number) => void = () => {}) => {
      const open = ++latestOpen;
      const pending = { logId: source.id, forgotten: false };
      openings.add(pending);
      return serial(async () => {
        current = null;
        try {
          const { view, key, followedBytes } = await index(source, onProgress, () => open !== latestOpen);
          const { forgotten } = pending;
          current = { source, open, engineRestarts: getEngine().restarts(), followedBytes, followed: false, storedKey: key, lastStoredAtMs: null, forgotten };
          if (forgotten) await quietly(() => dropIndex(key));
          // Only real combat logs are remembered.
          else if (view.logVersion !== null) await quietly(() => rememberLog(db, source, view, now()));
          return view;
        } finally {
          openings.delete(pending);
        }
      });
    },
    recentLogs: async (): Promise<RecentLog[]> => {
      const records = await recentRecords(db);
      const gone = await Promise.all(records.map((record) => record.handle !== undefined && fileGone(record.handle)));
      await Promise.all(records.filter((_, i) => gone[i]).map((record) => quietly(() => unlist(record.id))));
      return records.filter((_, i) => !gone[i]).map((record) => ({
        id: record.id,
        fileName: record.fileName,
        sizeBytes: record.sizeBytes,
        zone: record.zone,
        startUnixMs: record.startUnixMs,
        pullCount: record.pullCount,
        openedAtUnixMs: record.openedAtUnixMs,
        exists: record.handle !== undefined,
      }));
    },
    reopenRecent: async (id: string): Promise<LogSource> => {
      const record = await db.get<RecentRecord>('recent', id);
      if (!record) throw 'This log is no longer in the recent list.';
      try {
        return await reopenHandle(record.handle);
      } catch (err) {
        if (!fileMissing(err)) throw err;
        await quietly(() => unlist(id));
        throw t('error.fileGone');
      }
    },
    removeRecent: forgetLog,
    quickOverview: (logId: string, fightIndex: number, filter: ReportFilter | null) =>
      report<QuickOverview>(logId, [fightIndex], 'quick_overview', { fightIndex, filter }),
    damageDoneReport: pull<DamageReport>('damage_done_report'),
    healingReport: pull<HealingReport>('healing_report'),
    damageTakenReport: pull<DamageTakenReport>('damage_taken_report'),
    playerDetail: (logId: string, fightIndex: number, player: number, metric: Metric, filter: ReportFilter, scope: Scope) =>
      report<PlayerDetail>(logId, [fightIndex], 'player_detail', { fightIndex, player, metric, filter, scope }),
    playerOverview: (logId: string, fightIndex: number, player: number, filter: ReportFilter) =>
      report<PlayerOverview>(logId, [fightIndex], 'player_overview', { fightIndex, player, filter }),
    setupTable: (logId: string, fightIndex: number) => report<SetupTable>(logId, [fightIndex], 'setup_table', { fightIndex }),
    abilityDetail: (logId: string, fightIndex: number, player: number, spell: number, pet: string | null, metric: Metric, filter: ReportFilter, scope: Scope) =>
      report<AbilityDetail>(logId, [fightIndex], 'ability_detail', { fightIndex, player, spell, pet, metric, filter, scope }),
    targetDetail: (logId: string, fightIndex: number, name: string, filter: ReportFilter, scope: Scope) =>
      report<TargetDetail>(logId, [fightIndex], 'target_detail', { fightIndex, name, filter, scope }),
    deathsReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope) =>
      report<DeathsReport>(logId, [fightIndex], 'deaths_report', { fightIndex, filter, scope }),
    replay: (logId: string, fightIndex: number) =>
      report<ReplayData>(logId, [fightIndex], 'replay', { fightIndex }),
    replayMeter: (logId: string, fightIndex: number, filter: ReportFilter, category: MeterCategory, expand: number | null) =>
      report<MeterData>(logId, [fightIndex], 'replay_meter', { fightIndex, filter, category, expand }),
    castsReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, group: Dimension, hideProcs: boolean) =>
      report<CastsReport>(logId, [fightIndex], 'casts_report', { fightIndex, filter, scope, group, hideProcs }),
    aurasReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, kind: AuraKind, group: Dimension) =>
      report<AurasReport>(logId, [fightIndex], 'auras_report', { fightIndex, filter, scope, kind, group }),
    breakdownReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, metric: ScopeMetric, group: Dimension) =>
      report<Breakdown>(logId, [fightIndex], 'breakdown_report', { fightIndex, filter, scope, metric, group }),
    filterOptions: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, metric: ScopeMetric, dimension: Dimension) =>
      report<FilterOption[]>(logId, [fightIndex], 'filter_options', { fightIndex, filter, scope, metric, dimension }),
    interruptsReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, group: Dimension) =>
      report<InterruptsReport>(logId, [fightIndex], 'interrupts_report', { fightIndex, filter, scope, group }),
    resourcesReport: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope) =>
      report<ResourcesReport>(logId, [fightIndex], 'resources_report', { fightIndex, filter, scope }),
    events: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, metric: ScopeMetric, options: ViewOptions, page: EventsPageRequest) =>
      report<EventsPage>(logId, [fightIndex], 'events', { fightIndex, filter, scope, metric, options, page }),
    timeline: (logId: string, fightIndex: number, filter: ReportFilter, scope: Scope, metric: ScopeMetric, lanes: Dimension, options: ViewOptions, window: { startMs: number; endMs: number }) =>
      report<Timeline>(logId, [fightIndex], 'timeline', { fightIndex, filter, scope, metric, lanes, options, window }),
    comparePulls: (logId: string, fightA: number, fightB: number, attribution: Attribution, includeOverkill: boolean, deathCutoff: number | null) =>
      report<PullComparison>(logId, [fightA, fightB], 'compare_pulls', { fightA, fightB, attribution, includeOverkill, deathCutoff }),
  };
}

let sharedEngine: Engine | null = null;

export const api = createClient({
  engine: () => (sharedEngine ??= workerEngine()),
  dungeons: dungeonsJson,
  channelSpells: channelSpellsJson,
  spellClasses: spellClassesJson,
  talentTrees: talentTreesJson,
  db: browserDatabase,
  now: Date.now,
});
