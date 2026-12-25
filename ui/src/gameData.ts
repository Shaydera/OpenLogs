import type { DataGame, MapArtTable, RaidMapTable, RaidMapTile, RaidRoom, RaidRoomTable, ReplayData } from './api/types';
import { APP_VERSION } from './build';
import { currentDataGame, subscribeCurrentGame } from './currentGame';

/** Game data shipped next to the app in `game-data/`, written by `openlogs-cli export-game-data`. */
export interface GameDataManifest {
  /** When the tables were downloaded from wago.tools (a real instant, Unix ms). */
  fetchedUnixMs: number;
  /** The retail build the tables come from; absent in an export made before it was recorded. */
  build?: string;
  spellIcons: number;
  /** Absent in an export made before channel spells were exported. */
  channelSpells?: number;
  /** Absent in an export made before class spells were exported. */
  spellClasses?: number;
  dungeons: number;
  bossPortraits: number;
  /** Absent in an export made before map art was exported. */
  mapArt?: number;
  /** Absent in an export made before the player overview's tables. */
  items?: number;
  enchants?: number;
  talentLayouts?: number;
  /** The spell tables of the Forever build, in `forever/`; absent in an export made before them. */
  forever?: {
    build: string;
    spellIcons: number;
    channelSpells: number;
    spellClasses: number;
    talentTrees?: number;
    items?: number;
    enchants?: number;
    talentLayouts?: number;
  };
}

export interface ItemInfo {
  name: string;
  quality: number;
  icon: string | null;
}

export interface EnchantInfo {
  name: string;
  tier: number | null;
}

export interface LayoutNode {
  id: number;
  col: number;
  row: number;
  kind: 'single' | 'tiered' | 'choice';
  entries: { id: number; name: string; icon: string | null; maxRank: number }[];
}

export interface LayoutTree {
  id: number;
  name: string;
  nodes: LayoutNode[];
  edges: [number, number][];
}

/** The side `entry` of a hero choice node that picks hero tree `tree`. */
export interface HeroChoice {
  node: number;
  entry: number;
  tree: number;
}

export interface TalentLayout {
  trees: LayoutTree[];
  hero: LayoutTree[];
  /** Absent in an export made before the hero choice was exported. */
  heroChoices?: HeroChoice[];
}

/** Spell ID → icon name, as sorted parallel arrays. */
export interface SpellIcons {
  ids: Uint32Array;
  icons: Uint32Array;
  names: string[];
}

export interface IconTables {
  /** Of the open log's game. */
  spells: SpellIcons | null;
  /** Encounter ID → Encounter Journal portrait name. */
  portraits: Record<string, string> | null;
  mapArt: MapArtTable | null;
  /** The Forever raids' minimaps; `null` while the open log is from another game. */
  raidMaps: RaidMapTable | null;
  raidRooms: RaidRoomTable | null;
}

const DIRECTORY = `${import.meta.env.BASE_URL}game-data/`;
/** Written by `openlogs-cli export-raid-maps`. */
const RAID_MAPS_DIRECTORY = `${import.meta.env.BASE_URL}raid-maps/`;
/** Written by `openlogs-cli export-raid-rooms`. */
const RAID_ROOMS_DIRECTORY = `${import.meta.env.BASE_URL}raid-rooms/`;

/** `null` when the app ships without the file; a dev server answers missing files with its page. */
async function fetchText(url: string, init?: RequestInit): Promise<string | null> {
  const response = await fetch(url, init);
  if (response.status === 404 || (response.ok && !response.headers.get('content-type')?.includes('json'))) return null;
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.text();
}

let manifestRequest: Promise<GameDataManifest | null> | null = null;

/** `null` without game data. A failed request is not remembered, so the next call tries again. */
export function gameDataManifest(): Promise<GameDataManifest | null> {
  manifestRequest ??= fetchText(`${DIRECTORY}manifest.json`).then((text) => (text === null ? null : (JSON.parse(text) as GameDataManifest)));
  return manifestRequest.catch(() => {
    manifestRequest = null;
    return null;
  });
}

/** A table named by the manifest; the manifest's time keeps browser caches from serving an older export. */
async function tableText(file: string, game: DataGame = 'retail'): Promise<string | null> {
  const manifest = await gameDataManifest();
  if (!manifest || (game === 'forever' && !manifest.forever)) return null;
  const path = game === 'forever' ? `forever/${file}` : file;
  return fetchText(`${DIRECTORY}${path}?v=${manifest.fetchedUnixMs}`);
}

export const raidMapTileUrl = (table: RaidMapTable, tile: RaidMapTile): string => `${RAID_MAPS_DIRECTORY}${tile.file}.jpg?v=${table.build}`;

/** The rooms ship with the app, so its version keeps browser caches from mixing two exports. */
export const raidRoomUrl = (file: string): string => `${RAID_ROOMS_DIRECTORY}${file}?v=${APP_VERSION}`;

/** Encounter IDs of the two games may collide, so the raid has to match as well. */
export function roomOf(table: RaidRoomTable | null, { encounterId, instanceId }: Pick<ReplayData, 'encounterId' | 'instanceId'>): RaidRoom | null {
  const room = table?.rooms[encounterId];
  return room?.raid === instanceId ? room : null;
}

/** The Mythic+ dungeon table for the engine. */
export const dungeonsJson = (): Promise<string | null> => tableText('dungeons.json').catch(() => null);

/** The spells the game channels, for the engine. */
export const channelSpellsJson = (game: DataGame): Promise<string | null> => tableText('channel-spells.json', game).catch(() => null);

/** The class and crowd-control spells, for the engine. */
export const spellClassesJson = (game: DataGame): Promise<string | null> => tableText('spell-classes.json', game).catch(() => null);

/** The talent trees a Forever player's spec comes from, for the engine; no other game has them. */
export async function talentTreesJson(game: DataGame): Promise<string | null> {
  const manifest = await gameDataManifest();
  if (game !== 'forever' || !manifest?.forever?.talentTrees) return null;
  return tableText('talent-trees.json', game).catch(() => null);
}

type SetupTable = 'items' | 'enchants' | 'talentLayouts';

const setupTables = new Map<string, Promise<unknown>>();

/** Loaded on first use and kept. `null` when the export lacks the table; a failed fetch rejects and is tried again on the next call. */
function setupTable<Raw, T>(table: SetupTable, file: string, game: DataGame, parse: (raw: Raw) => T): Promise<T | null> {
  const key = `${table}:${game}`;
  const cached = setupTables.get(key);
  if (cached) return cached as Promise<T | null>;
  const request = gameDataManifest()
    .then((manifest) => ((game === 'forever' ? manifest?.forever?.[table] : manifest?.[table]) ? tableText(file, game) : null))
    .then((text) => (text === null ? null : parse(JSON.parse(text) as Raw)));
  setupTables.set(key, request);
  const forget = () => void setupTables.delete(key);
  request.then((loaded) => loaded === null && forget(), forget);
  return request;
}

const iconAt = (names: string[], index: number): string | null => (index < 0 ? null : (names[index] ?? null));

interface RawItems {
  ids: number[];
  names: string[];
  quality: number[];
  icons: number[];
  iconNames: string[];
}

interface RawEnchants {
  ids: number[];
  names: string[];
  tiers: number[];
}

type RawTree = Omit<LayoutTree, 'nodes'> & { nodes: (Omit<LayoutNode, 'entries'> & { entries: (Omit<LayoutNode['entries'][number], 'icon'> & { icon: number })[] })[] };

interface RawLayouts {
  layouts: Record<string, { trees: RawTree[]; hero: RawTree[]; heroChoices?: HeroChoice[] }>;
  iconNames: string[];
}

export const itemTable = (game: DataGame): Promise<Map<number, ItemInfo> | null> =>
  setupTable('items', 'items.json', game, (raw: RawItems) =>
    new Map(raw.ids.map((id, i) => [id, { name: raw.names[i], quality: raw.quality[i], icon: iconAt(raw.iconNames, raw.icons[i]) }])),
  );

/** The export stores tier 0 for an enchant without one. */
export const enchantTable = (game: DataGame): Promise<Map<number, EnchantInfo> | null> =>
  setupTable('enchants', 'enchants.json', game, (raw: RawEnchants) =>
    new Map(raw.ids.map((id, i) => [id, { name: raw.names[i], tier: raw.tiers[i] || null }])),
  );

/** By spec ID (Retail) or class ID (Forever), as `SetupDto.layoutKey`. */
export const talentLayouts = (game: DataGame): Promise<Record<string, TalentLayout> | null> =>
  setupTable('talentLayouts', 'talent-layouts.json', game, (raw: RawLayouts) => {
    const resolve = (trees: RawTree[]): LayoutTree[] =>
      trees.map((tree) => ({
        ...tree,
        nodes: tree.nodes.map((node) => ({
          ...node,
          entries: node.entries.map((entry) => ({ ...entry, icon: iconAt(raw.iconNames, entry.icon) })),
        })),
      }));
    return Object.fromEntries(Object.entries(raw.layouts).map(([key, layout]) => [key, { ...layout, trees: resolve(layout.trees), hero: resolve(layout.hero) }]));
  });

/** Decodes the export's spell IDs, stored as differences to the previous ID. */
export function decodeSpellIcons(table: { ids: number[]; icons: number[]; names: string[] }): SpellIcons {
  const ids = new Uint32Array(table.ids.length);
  let id = 0;
  table.ids.forEach((delta, i) => {
    id += delta;
    ids[i] = id;
  });
  return { ids, icons: Uint32Array.from(table.icons), names: table.names };
}

export function spellIconName(spells: SpellIcons, spellId: number): string | null {
  let low = 0;
  let high = spells.ids.length - 1;
  while (low <= high) {
    const middle = (low + high) >>> 1;
    const id = spells.ids[middle];
    if (id === spellId) return spells.names[spells.icons[middle]] ?? null;
    if (id < spellId) low = middle + 1;
    else high = middle - 1;
  }
  return null;
}

/** A table that could not be loaded is asked for again after this long. */
const RETRY_MS = 30_000;

const spellIcons: Record<DataGame, SpellIcons | null> = { retail: null, forever: null };
let portraits: IconTables['portraits'] = null;
let mapArt: IconTables['mapArt'] = null;
let raidMaps: IconTables['raidMaps'] = null;
let raidRooms: IconTables['raidRooms'] = null;
let tables: IconTables = { spells: null, portraits: null, mapArt: null, raidMaps: null, raidRooms: null };
const listeners = new Set<() => void>();
/** By table, and for spell icons by game too, such as `spells:forever`. */
const nextAttempt = new Map<string, number>();

function publish() {
  const game = currentDataGame();
  tables = { spells: spellIcons[game], portraits, mapArt, raidMaps: game === 'forever' ? raidMaps : null, raidRooms };
  listeners.forEach((listener) => listener());
}

function loadTable(table: string, loaded: boolean, read: () => Promise<string | null>, keep: (text: string) => void) {
  if (loaded || Date.now() < (nextAttempt.get(table) ?? 0)) return;
  nextAttempt.set(table, Number.POSITIVE_INFINITY);
  void read()
    .then((text) => {
      if (text === null) throw new Error(`${table} is missing`);
      keep(text);
      publish();
    })
    .catch(() => nextAttempt.set(table, Date.now() + RETRY_MS));
}

/** Components re-render through `subscribeIconTables` when the tables arrive or the open log's game changes. */
export function loadIconTables() {
  const game = currentDataGame();
  loadTable(`spells:${game}`, spellIcons[game] !== null, () => tableText('spell-icons.json', game), (text) => {
    spellIcons[game] = decodeSpellIcons(JSON.parse(text));
  });
  loadTable('portraits', portraits !== null, () => tableText('boss-portraits.json'), (text) => {
    portraits = JSON.parse(text);
  });
  loadTable('mapArt', mapArt !== null, () => tableText('map-art.json'), (text) => {
    mapArt = JSON.parse(text);
  });
  loadTable('raidRooms', raidRooms !== null, () => fetchText(`${RAID_ROOMS_DIRECTORY}rooms.json`, { cache: 'no-cache' }), (text) => {
    raidRooms = JSON.parse(text);
  });
  if (game !== 'forever') return;
  loadTable('raidMaps', raidMaps !== null, () => fetchText(`${RAID_MAPS_DIRECTORY}maps.json`, { cache: 'no-cache' }), (text) => {
    raidMaps = JSON.parse(text);
  });
}

subscribeCurrentGame(() => {
  publish();
  // The tables load on first use (`useIconSrc`); before that, a game change has nothing to load for.
  if (listeners.size > 0) loadIconTables();
});

export const iconTables = () => tables;

export function subscribeIconTables(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
