import type { ReplayAura, ReplayCast, ReplayDeath, ReplayHealthTrack, ReplayPowerTrack, ReplayTrack, ReplayUnit } from '../../api/types';
import type { HudIndex } from './hudIndex';

export const STALE_MS = 2000;
/** The uiMapID of a sample the log placed on no known map. */
export const UNKNOWN_MAP = 0;
/** An enemy or pet with neither position nor health logged for longer than this has left: despawned, or a corpse the pull moved on from. */
export const NPC_GONE_MS = 5_000;
/** How long an instant or an interrupted cast stays on a nameplate. */
const CAST_SHOWN_MS = 1_000;
/** Runs by itself beside what the hunter casts. */
const AUTO_SHOT = 75;
/** A jump to a death starts this long before it, so the replay shows the run-up. */
const DEATH_LEAD_MS = 5_000;

/** Where a jump to the death at `deathMs` starts: the run-up before it, not before `floorMs`. */
export function deathJumpMs(deathMs: number, floorMs = 0): number {
  return Math.max(deathMs - DEATH_LEAD_MS, floorMs);
}

export function groupBy<T>(items: T[], key: (item: T) => number): Map<number, T[]> {
  const groups = new Map<number, T[]>();
  for (const item of items) {
    const group = groups.get(key(item));
    if (group) group.push(item);
    else groups.set(key(item), [item]);
  }
  return groups;
}

export type Placement = { x: number; y: number; facing: number; stale: boolean; dead: boolean } | null;

/** Index of the last element of the sorted `values` that is `<= t`; -1 when all are later. */
export function lastAtOrBefore(values: ArrayLike<number>, t: number): number {
  let lo = 0;
  let hi = values.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (values[mid] <= t) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

function lerpAngle(from: number, to: number, f: number): number {
  const turn = ((((to - from) % (2 * Math.PI)) + 3 * Math.PI) % (2 * Math.PI)) - Math.PI;
  return from + turn * f;
}

/** Between which samples `t` lies: `share` of the way from sample `i` to the next. Across a gap in the log the last one holds. */
export function sampleAt(times: number[], t: number): { i: number; share: number; stale: boolean } | null {
  const i = lastAtOrBefore(times, t);
  if (i < 0) return null;
  if (i + 1 >= times.length) return { i, share: 0, stale: t - times[i] > STALE_MS };
  const gap = times[i + 1] - times[i];
  return gap > STALE_MS ? { i, share: 0, stale: true } : { i, share: (t - times[i]) / gap, stale: false };
}

function placementOn(track: ReplayTrack, t: number): { x: number; y: number; facing: number; stale: boolean } | null {
  const at = sampleAt(track.t, t);
  if (!at) return null;
  const { i, share, stale } = at;
  if (share === 0) return { x: track.x[i], y: track.y[i], facing: track.facing[i], stale };
  return {
    x: track.x[i] + (track.x[i + 1] - track.x[i]) * share,
    y: track.y[i] + (track.y[i + 1] - track.y[i]) * share,
    facing: lerpAngle(track.facing[i], track.facing[i + 1], share),
    stale,
  };
}

/** The latest of the sorted `deaths` at or before `t`, the one that may hold the unit in place. */
export function deathAt(deaths: ReplayDeath[], t: number): ReplayDeath | undefined {
  let death: ReplayDeath | undefined;
  for (const candidate of deaths) {
    if (candidate.t > t) break;
    death = candidate;
  }
  return death;
}

/** Whether `death` (from `deathAt`) holds the unit dead at `t`: from the death until it was brought back. */
export function isDeadAt(death: ReplayDeath | undefined, t: number): death is ReplayDeath {
  return death !== undefined && t >= death.t && (death.until === null || t < death.until);
}

/** Where a unit is at `t`; `null` before its first sample. A dead unit stays where it died. */
export function placementAt(track: ReplayTrack, t: number, death?: ReplayDeath): Placement {
  const dead = isDeadAt(death, t);
  const placed = placementOn(track, dead ? death.t : t);
  return placed && { ...placed, stale: dead ? false : placed.stale, dead };
}

/** The uiMapID of the sample `placementAt` places the unit by at `t` (where it died while dead); `UNKNOWN_MAP` before its first sample. */
export function floorAt(track: ReplayTrack, t: number, death?: ReplayDeath): number {
  const i = lastAtOrBefore(track.t, isDeadAt(death, t) ? death.t : t);
  return i < 0 ? UNKNOWN_MAP : track.map[i];
}

/** From when a unit counts as gone: never for a player, else `NPC_GONE_MS` after its last logged position or health. */
export function goneAfterMs(kind: ReplayUnit['kind'], track: ReplayTrack | undefined, health: ReplayHealthTrack | undefined): number {
  if (kind === 'player') return Infinity;
  return Math.max(track?.t.at(-1) ?? -Infinity, health?.t.at(-1) ?? -Infinity) + NPC_GONE_MS;
}

function lastBegun(casts: ReplayCast[], matches: (cast: ReplayCast) => boolean): ReplayCast | null {
  return casts.reduce<ReplayCast | null>((last, cast) => (matches(cast) && (!last || cast.startMs >= last.startMs) ? cast : last), null);
}

const isAutoShot = ({ spellId }: ReplayCast) => spellId === AUTO_SHOT;

/** The cast with a cast time that a unit has running at `t`, the one begun last; Auto Shot only without another. */
export function castAt(casts: ReplayCast[], t: number): { cast: ReplayCast; progress: number } | null {
  const running = casts.filter(({ startMs, endMs }) => endMs > startMs && startMs <= t && t <= endMs);
  const cast = lastBegun(running, (other) => !isAutoShot(other)) ?? lastBegun(running, isAutoShot);
  return cast && { cast, progress: (t - cast.startMs) / (cast.endMs - cast.startMs) };
}

export interface PlateCast {
  cast: ReplayCast;
  state: 'running' | 'interrupted' | 'instant';
  /** 0..1 */
  progress: number;
}

/** What a unit's nameplate shows at `t`: a running cast, else one interrupted or an instant one within the last second. */
export function plateCastAt(casts: ReplayCast[], t: number): PlateCast | null {
  const running = castAt(casts, t);
  if (running && !isAutoShot(running.cast)) return { ...running, state: 'running' };
  const justNow = (ms: number) => ms <= t && t < ms + CAST_SHOWN_MS;
  const interrupted = lastBegun(casts, (cast) => cast.outcome === 'interrupted' && !isAutoShot(cast) && justNow(cast.endMs));
  if (interrupted) return { cast: interrupted, state: 'interrupted', progress: 1 };
  const instant = lastBegun(casts, (cast) => cast.endMs === cast.startMs && !isAutoShot(cast) && justNow(cast.startMs));
  return instant && { cast: instant, state: 'instant', progress: 1 };
}

/** The auras on `target` that are up at `t`. */
export function aurasAt(auras: ReplayAura[], target: number, t: number): ReplayAura[] {
  return auras.filter((aura) => aura.target === target && aura.startMs <= t && t < aura.endMs);
}

/** The stack count at `t`; `null` when the aura is not up or never logged stacks. */
export function stacksAt(aura: ReplayAura, t: number): number | null {
  if (t < aura.startMs || t >= aura.endMs || aura.stacks.length === 0) return null;
  let found: number | null = null;
  for (const change of aura.stacks) {
    if (change.t > t) break;
    found = change.stacks;
  }
  return found;
}

/** The last logged health at or before `t`; `null` before the first sample. */
export function healthAt(track: ReplayHealthTrack, t: number): { current: number; max: number } | null {
  const i = lastAtOrBefore(track.t, t);
  return i < 0 ? null : { current: track.current[i], max: track.max[i] };
}

/** `null` before the first sample and for an empty pool. */
export function powerOn(track: ReplayPowerTrack, t: number): { powerType: number; current: number; max: number } | null {
  const i = lastAtOrBefore(track.t, t);
  return i >= 0 && track.max[i] > 0 ? { powerType: track.powerType, current: track.current[i], max: track.max[i] } : null;
}

/** The latest primary-power sample of `actor` at or before `t`; `null` before the first one or without any. */
export function powerAt(hud: HudIndex, actor: number, t: number): { powerType: number; current: number; max: number } | null {
  const track = hud.power.get(actor);
  return track ? powerOn(track, t) : null;
}

/** The unit `actor` targets at `t`: the latest change at or before it. */
export function targetAt(hud: HudIndex, actor: number, t: number): number | null {
  const track = hud.targets.get(actor);
  const i = track ? lastAtOrBefore(track.t, t) : -1;
  return track && i >= 0 ? track.target[i] : null;
}
