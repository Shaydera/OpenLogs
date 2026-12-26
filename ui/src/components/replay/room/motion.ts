import type { ReplayDeath, ReplayTrack } from '../../../api/types';
import { STALE_MS, deathAt, isDeadAt, lastAtOrBefore, sampleAt } from '../playback';
import type { StageUnit } from '../stageDraw';

export type Movement = 'stand' | 'walk' | 'run' | 'death';

export interface ClipLength {
  movement: Movement;
  lengthMs: number;
  /** How fast its steps carry a model at scale 1; 0 where the game does not say. */
  yardsPerSecond: number;
}

export interface ClipPoint {
  movement: Movement;
  atMs: number;
}

/** `share` of `now`, the rest of `before`; without `before` it is all `now`. */
export interface Pose {
  now: ClipPoint;
  before: ClipPoint | null;
  share: number;
}

type Gait = Exclude<Movement, 'death'>;

const STEP_MS = 100;
/** The speed at a moment is that over this long around it. */
const WINDOW_STEPS = 4;
const WALKS_FROM_YD_S = 1;
const RUNS_FROM_YD_S = 4.5;
/** What is faster was moved by the game, not by its feet. */
const TOO_FAST_YD_S = 50;
/** A place logged again only a few times a second also jumps, but not this far. */
const JUMP_YD = 8;
const SHORTEST_GAIT_MS = 400;
const BLEND_MS = 250;
const DYING_SHARE = 0.02;

const STAND_INS: Record<Movement, Movement[]> = { stand: ['stand'], walk: ['walk', 'run', 'stand'], run: ['run', 'walk', 'stand'], death: ['death', 'stand'] };

/** What the unit on `track` does at `t`. `fallenForMs`: how long ago the pull ended, for one that lies dead then, else `null`. */
export function motionOf(track: ReplayTrack, deaths: ReplayDeath[], clips: ClipLength[], scale: number): (t: number, fallenForMs: number | null) => Pose {
  const { gaits: logged, walkedAt } = gaitsOf(track);
  const clipFor = (wanted: Movement) => STAND_INS[wanted].flatMap((movement) => clips.find((known) => known.movement === movement) ?? [])[0];
  const gaits = logged.map(({ from, gait }) => ({ from, clip: clipFor(gait) })).filter(({ clip }, i, all) => i === 0 || clip !== all[i - 1].clip);
  const starts = gaits.map(({ from }) => from);

  const pointOf = (clip: ClipLength | undefined, sinceMs: number, walkedYd: number): ClipPoint => {
    if (!clip) return { movement: 'stand', atMs: 0 };
    const { movement, lengthMs, yardsPerSecond } = clip;
    if (movement === 'death') return { movement, atMs: Math.min(sinceMs, lengthMs) };
    const isStep = movement !== 'stand' && yardsPerSecond > 0;
    return { movement, atMs: (isStep ? (walkedYd / (yardsPerSecond * scale)) * 1000 : sinceMs) % lengthMs };
  };
  const gaitPoint = (i: number, t: number) => pointOf(gaits[i].clip, t - gaits[i].from, walkedAt(t) - walkedAt(gaits[i].from));
  const blended = (now: ClipPoint, sinceMs: number, before: () => ClipPoint): Pose => {
    const earlier = sinceMs < BLEND_MS ? before() : null;
    return earlier && earlier.movement !== now.movement ? { now, before: earlier, share: sinceMs / BLEND_MS } : { now, before: null, share: 1 };
  };
  const alive = (t: number): Pose => {
    const i = Math.max(0, lastAtOrBefore(starts, t));
    return blended(gaitPoint(i, t), i === 0 ? Infinity : t - gaits[i].from, () => gaitPoint(i - 1, t));
  };

  return (t, fallenForMs) => {
    const death = deathAt(deaths, t);
    const [at, deadForMs] = isDeadAt(death, t) ? [death.t, t - death.t + (fallenForMs ?? 0)] : [t, fallenForMs];
    return deadForMs === null ? alive(t) : blended(pointOf(clipFor('death'), deadForMs, 0), deadForMs, () => alive(at).now);
  };
}

/** Whether a unit still standing when a kill ends dies with it. The log names its death only after the pull. */
export function fallsAtTheEnd({ unit, health }: StageUnit): boolean {
  const last = (health?.t.length ?? 0) - 1;
  return unit.kind === 'boss' && health !== undefined && last >= 0 && health.current[last] < health.max[last] * DYING_SHARE;
}

/** When the unit stands, walks and runs, and how far it had come by then. */
function gaitsOf(track: ReplayTrack): { gaits: { from: number; gait: Gait }[]; walkedAt(t: number): number } {
  const { t: times } = track;
  const [first, last] = [times[0] ?? 0, times.at(-1) ?? 0];
  const { x, y } = withoutJumps(track);
  const places = Array.from({ length: Math.ceil((last - first) / STEP_MS) + 1 }, (_, step) => {
    const { i, share } = sampleAt(times, Math.min(first + step * STEP_MS, last)) ?? { i: 0, share: 0 };
    const between = (values: number[]) => (share === 0 ? (values[i] ?? 0) : values[i] + (values[i + 1] - values[i]) * share);
    return [between(x), between(y)];
  });
  const distance = (from: number, to: number) => {
    const [a, b] = [places[Math.max(from, 0)], places[Math.min(to, places.length - 1)]];
    return Math.hypot(b[0] - a[0], b[1] - a[1]);
  };

  const walked = [0];
  for (let step = 1; step < places.length; step++) walked.push(walked[step - 1] + distance(step - 1, step));

  const gaits: { from: number; gait: Gait }[] = [];
  places.forEach((_, step) => {
    const speed = (distance(step - WINDOW_STEPS / 2, step + WINDOW_STEPS / 2) / (WINDOW_STEPS * STEP_MS)) * 1000;
    const gait = speed < WALKS_FROM_YD_S || speed > TOO_FAST_YD_S ? 'stand' : speed < RUNS_FROM_YD_S ? 'walk' : 'run';
    if (gaits.at(-1)?.gait !== gait) gaits.push({ from: first + step * STEP_MS, gait });
  });

  return {
    gaits: withoutShortOnes(gaits),
    walkedAt(t) {
      const at = Math.min(Math.max((t - first) / STEP_MS, 0), walked.length - 1);
      const step = Math.floor(at);
      return walked[step] + ((walked[step + 1] ?? walked[step]) - walked[step]) * (at - step);
    },
  };
}

function withoutShortOnes(gaits: { from: number; gait: Gait }[]): { from: number; gait: Gait }[] {
  const kept: { from: number; gait: Gait }[] = [];
  gaits.forEach((gait, i) => {
    const isShort = i > 0 && i + 1 < gaits.length && gaits[i + 1].from - gait.from < SHORTEST_GAIT_MS;
    if (!isShort && kept.at(-1)?.gait !== gait.gait) kept.push(gait);
  });
  return kept;
}

/** The track's places as if the unit had stayed where a jump began. */
function withoutJumps({ t, x, y }: ReplayTrack): { x: number[]; y: number[] } {
  const path = { x: [...x], y: [...y] };
  let [east, north] = [0, 0];
  for (let i = 1; i < t.length; i++) {
    const [dx, dy] = [x[i] - x[i - 1], y[i] - y[i - 1]];
    const [yards, ms] = [Math.hypot(dx, dy), t[i] - t[i - 1]];
    if (ms > STALE_MS || (yards > JUMP_YD && yards * 1000 > TOO_FAST_YD_S * ms)) {
      east += dx;
      north += dy;
    }
    path.x[i] -= east;
    path.y[i] -= north;
  }
  return path;
}
