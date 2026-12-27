import type { ReplayDeath, ReplayTrack } from '../../../api/types';
import { deathAt, isDeadAt, lastAtOrBefore } from '../playback';
import type { StageUnit } from '../stageDraw';
import { type Gait, strideOf } from './stride';

export type Movement = Gait | 'death';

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

const BLEND_MS = 250;
const DYING_SHARE = 0.02;

const STAND_INS: Record<Movement, Movement[]> = { stand: ['stand'], walk: ['walk', 'run', 'stand'], run: ['run', 'walk', 'stand'], death: ['death', 'stand'] };

export interface Motion {
  /** What the unit does at `t`. `fallenForMs`: how long ago the pull ended, for one that lies dead then, else `null`. */
  poseAt(t: number, fallenForMs: number | null): Pose;
  /** Which way its body is turned, like a logged facing. */
  headingAt(t: number): number;
}

export function motionOf(track: ReplayTrack, deaths: ReplayDeath[], clips: ClipLength[], scale: number): Motion {
  const { gaits: logged, walkedAt, headingAt } = strideOf(track);
  const clipFor = (wanted: Movement) => STAND_INS[wanted].flatMap((movement) => clips.find((known) => known.movement === movement) ?? [])[0];
  const gaits = logged.map(({ from, gait }) => ({ from, clip: clipFor(gait) })).filter(({ clip }, i, all) => i === 0 || clip !== all[i - 1].clip);
  const starts = gaits.map(({ from }) => from);

  const pointOf = (clip: ClipLength | undefined, sinceMs: number, walkedYd: number): ClipPoint => {
    if (!clip) return { movement: 'stand', atMs: 0 };
    const { movement, lengthMs, yardsPerSecond } = clip;
    if (movement === 'death') return { movement, atMs: Math.min(sinceMs, lengthMs) };
    const isStep = movement !== 'stand' && yardsPerSecond > 0;
    const atMs = (isStep ? (walkedYd / (yardsPerSecond * scale)) * 1000 : sinceMs) % lengthMs;
    return { movement, atMs: atMs < 0 ? atMs + lengthMs : atMs };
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

  return {
    poseAt(t, fallenForMs) {
      const death = deathAt(deaths, t);
      const [at, deadForMs] = isDeadAt(death, t) ? [death.t, t - death.t + (fallenForMs ?? 0)] : [t, fallenForMs];
      return deadForMs === null ? alive(t) : blended(pointOf(clipFor('death'), deadForMs, 0), deadForMs, () => alive(at).now);
    },
    headingAt(t) {
      const death = deathAt(deaths, t);
      return headingAt(isDeadAt(death, t) ? death.t : t);
    },
  };
}

/** Whether a unit still standing when a kill ends dies with it. The log names its death only after the pull. */
export function fallsAtTheEnd({ unit, health }: StageUnit): boolean {
  const last = (health?.t.length ?? 0) - 1;
  return unit.kind === 'boss' && health !== undefined && last >= 0 && health.current[last] < health.max[last] * DYING_SHARE;
}
