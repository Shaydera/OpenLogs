import type { ReplayTrack } from '../../../api/types';
import { STALE_MS, sampleAt } from '../playback';

export type Gait = 'stand' | 'walk' | 'run';

interface GaitChange {
  from: number;
  gait: Gait;
  /** Whether it goes backwards. */
  isBack: boolean;
}

export interface Stride {
  gaits: GaitChange[];
  /** The way walked by then; steps back take from it. */
  walkedAt(t: number): number;
  /** Which way the body is turned: where the unit goes, where it looks while it stands. */
  headingAt(t: number): number;
}

const STEP_MS = 50;
/** The speed and direction at a moment are those over this long around it. */
const WINDOW_STEPS = 8;
const WALKS_FROM_YD_S = 1;
const RUNS_FROM_YD_S = 4.5;
/** What is faster was moved by the game, not by its feet. */
const TOO_FAST_YD_S = 50;
/** A place logged again only a few times a second also jumps, but not this far. */
const JUMP_YD = 8;
const SHORTEST_GAIT_MS = 400;
/** Between going sideways, which one does forwards, and back at an angle. */
const BACK_FROM_RADIANS = (112.5 / 180) * Math.PI;
/** A turn is spread over this many steps to both sides, twice. */
const TURN_STEPS = 3;

/** How the unit on `track` moves over the ground. */
export function strideOf(track: ReplayTrack): Stride {
  const { t: times, facing } = track;
  const [first, last] = [times[0] ?? 0, times.at(-1) ?? 0];
  const path = withoutJumps(track);
  const looks = unwound(facing);
  const steps = Array.from({ length: Math.ceil((last - first) / STEP_MS) + 1 }, (_, step) => {
    const { i, share } = sampleAt(times, Math.min(first + step * STEP_MS, last)) ?? { i: 0, share: 0 };
    const between = (values: number[]) => (share === 0 ? (values[i] ?? 0) : values[i] + (values[i + 1] - values[i]) * share);
    return { x: between(path.x), y: between(path.y), look: between(looks) };
  });
  const wayBetween = (from: number, to: number) => {
    const [a, b] = [steps[Math.max(from, 0)], steps[Math.min(to, steps.length - 1)]];
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    return { yards: Math.hypot(dx, dy), direction: Math.atan2(dy, dx) };
  };

  const moves = steps.map(({ look }, step) => {
    const { yards, direction } = wayBetween(step - WINDOW_STEPS / 2, step + WINDOW_STEPS / 2);
    const speed = (yards / (WINDOW_STEPS * STEP_MS)) * 1000;
    const gait: Gait = speed < WALKS_FROM_YD_S || speed > TOO_FAST_YD_S ? 'stand' : speed < RUNS_FROM_YD_S ? 'walk' : 'run';
    const aside = turnFrom(look, direction);
    return { gait, aside, isBack: gait !== 'stand' && Math.abs(aside) > BACK_FROM_RADIANS };
  });
  const gaits = withoutShortOnes(moves.map(({ gait, isBack }, step) => ({ from: first + step * STEP_MS, gait, isBack })));

  const walked = [0];
  const headings: number[] = [];
  let current = 0;
  let aside = 0;
  steps.forEach(({ look }, step) => {
    while (current + 1 < gaits.length && gaits[current + 1].from <= first + step * STEP_MS) current++;
    const { gait, isBack } = gaits[current];
    if (step > 0) walked.push(walked[step - 1] + wayBetween(step - 1, step).yards * (isBack ? -1 : 1));
    if (gait === 'stand') aside = 0;
    else if (moves[step].gait !== 'stand' && moves[step].isBack === isBack) aside = isBack ? turnFrom(Math.PI, moves[step].aside) : moves[step].aside;
    headings.push(look + aside);
  });
  const turned = softened(softened(headings));

  const at = (values: number[], t: number) => {
    const place = Math.min(Math.max((t - first) / STEP_MS, 0), values.length - 1);
    const step = Math.floor(place);
    return values[step] + ((values[step + 1] ?? values[step]) - values[step]) * (place - step);
  };
  return { gaits, walkedAt: (t) => at(walked, t), headingAt: (t) => at(turned, t) };
}

/** By how much to turn to get from one angle to another the short way round. */
function turnFrom(from: number, to: number): number {
  const turn = (to - from) % (2 * Math.PI);
  return turn > Math.PI ? turn - 2 * Math.PI : turn < -Math.PI ? turn + 2 * Math.PI : turn;
}

/** The angles without the jump of a whole turn at north. */
function unwound(angles: number[]): number[] {
  const whole = angles.slice(0, 1);
  for (let i = 1; i < angles.length; i++) whole.push(whole[i - 1] + turnFrom(angles[i - 1], angles[i]));
  return whole;
}

/** Each value as the mean of those around it. */
function softened(values: number[]): number[] {
  const sums = [0];
  for (const value of values) sums.push(sums[sums.length - 1] + value);
  return values.map((_, i) => {
    const [from, to] = [Math.max(i - TURN_STEPS, 0), Math.min(i + TURN_STEPS + 1, values.length)];
    return (sums[to] - sums[from]) / (to - from);
  });
}

/** The changes of gait alone, without gaits too short to be meant. */
function withoutShortOnes(steps: GaitChange[]): GaitChange[] {
  const isSame = (a: GaitChange | undefined, b: GaitChange) => a?.gait === b.gait && a.isBack === b.isBack;
  const changes = steps.filter((step, i) => !isSame(steps[i - 1], step));
  const kept: GaitChange[] = [];
  changes.forEach((change, i) => {
    const isShort = i > 0 && i + 1 < changes.length && changes[i + 1].from - change.from < SHORTEST_GAIT_MS;
    if (!isShort && !isSame(kept.at(-1), change)) kept.push(change);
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
