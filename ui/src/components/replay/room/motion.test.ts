import { describe, expect, it } from 'vitest';
import type { ReplayDeath, ReplayTrack } from '../../../api/types';
import type { StageUnit } from '../stageDraw';
import { type ClipLength, fallsAtTheEnd, motionOf } from './motion';

const clips: ClipLength[] = [
  { movement: 'stand', lengthMs: 2000, yardsPerSecond: 0 },
  { movement: 'walk', lengthMs: 1000, yardsPerSecond: 2.5 },
  { movement: 'run', lengthMs: 700, yardsPerSecond: 7 },
  { movement: 'death', lengthMs: 3000, yardsPerSecond: 0 },
];

/** Logged every 50 ms at the x that `at` gives. */
function track(endMs: number, at: (t: number) => number): ReplayTrack {
  const t = Array.from({ length: endMs / 50 + 1 }, (_, i) => i * 50);
  return { actor: 1, t, x: t.map(at), y: t.map(() => 0), facing: t.map(() => 0), map: t.map(() => 0) };
}

/** Stands, then runs north at 7 yd/s from the fifth to the tenth second. */
const runner = track(20_000, (t) => (Math.min(Math.max(t, 5000), 10_000) - 5000) * 0.007);
const died: ReplayDeath = { actor: 1, t: 12_000, until: null } as ReplayDeath;

describe('how a boss moves', () => {
  it('runs while the log moves it and stands before and after', () => {
    const { poseAt: pose } = motionOf(runner, [], clips, 1);

    expect([2000, 7000, 12_000].map((t) => pose(t, null).now.movement)).toEqual(['stand', 'run', 'stand']);
  });

  it('walks where it is slow, and keeps walking through a short stop', () => {
    const slow = track(10_000, (t) => 0.002 * (t < 5000 ? t : Math.max(t - 300, 5000)));
    const { poseAt: pose } = motionOf(slow, [], clips, 1);

    expect([3000, 5150, 7000].map((t) => pose(t, null).now.movement)).toEqual(['walk', 'walk', 'walk']);
  });

  it('does not run when the game sets it down somewhere else', () => {
    const jumper = track(10_000, (t) => (t < 5000 ? 0 : 15));
    const { poseAt: pose } = motionOf(jumper, [], clips, 1);

    expect([4900, 5000, 5100].map((t) => pose(t, null).now.movement)).toEqual(['stand', 'stand', 'stand']);
  });

  it('takes steps as long as it is big', () => {
    const steps = (scale: number) => {
      const { poseAt: pose } = motionOf(runner, [], clips, scale);
      return pose(6300, null).now.atMs - pose(6200, null).now.atMs;
    };

    expect(steps(1)).toBeCloseTo(100, 0);
    expect(steps(2)).toBeCloseTo(50, 0);
  });

  it('passes gradually from one movement to the next', () => {
    const { poseAt: pose } = motionOf(runner, [], clips, 1);
    const changes = Array.from({ length: 10 }, (_, i) => pose(4900 + i * 50, null)).filter(({ before }) => before);

    expect(changes.length).toBeGreaterThan(2);
    expect(changes.every(({ before, now }) => before!.movement === 'stand' && now.movement === 'run')).toBe(true);
    expect(changes.map(({ share }) => share)).toEqual(changes.map(({ share }) => share).toSorted((a, b) => a - b));
  });

  it('stays down after its death until it is brought back', () => {
    const { poseAt: pose } = motionOf(runner, [{ ...died, until: 16_000 }], clips, 1);

    expect(pose(13_000, null).now).toEqual({ movement: 'death', atMs: 1000 });
    expect(pose(15_900, null).now).toEqual({ movement: 'death', atMs: 3000 });
    expect(pose(16_000, null).now.movement).toBe('stand');
  });

  it('falls when the kill ends, and has fallen after a jump there', () => {
    const { poseAt: pose } = motionOf(runner, [], clips, 1);

    expect(pose(20_000, 500).now).toEqual({ movement: 'death', atMs: 500 });
    expect(pose(20_000, Infinity)).toEqual({ now: { movement: 'death', atMs: 3000 }, before: null, share: 1 });
  });

  it('goes on falling when it died just before the kill ended', () => {
    const { poseAt: pose } = motionOf(runner, [{ ...died, t: 19_800 }], clips, 1);

    expect(pose(20_000, 500).now).toEqual({ movement: 'death', atMs: 700 });
    expect(pose(20_000, Infinity).now).toEqual({ movement: 'death', atMs: 3000 });
  });

  it('shows the same moment the same way in any order', () => {
    const { poseAt: forwards } = motionOf(runner, [died], clips, 1);
    const { poseAt: backwards } = motionOf(runner, [died], clips, 1);
    const times = [1000, 5100, 8000, 10_050, 12_100, 19_000];

    const later = times.toReversed().map((t) => backwards(t, null));

    expect(times.map((t) => forwards(t, null))).toEqual(later.toReversed());
  });

  it('slides without a walk of its own instead of vanishing', () => {
    const { poseAt: pose } = motionOf(runner, [died], [clips[0]], 1);

    expect(pose(7000, null).now.movement).toBe('stand');
    expect(pose(13_000, null).now.movement).toBe('stand');
  });

  it('breathes on evenly while it slides', () => {
    const { poseAt: pose } = motionOf(runner, [], [clips[0]], 1);
    const before = pose(4500, null).now.atMs;

    for (let t = 4520; t < 11_000; t += 20) expect(pose(t, null)).toMatchObject({ now: { atMs: (before + t - 4500) % 2000 }, before: null });
  });
});

describe('where a figure turns', () => {
  const QUARTER = Math.PI / 2;
  /** The runner, which looks where `facing` says. */
  const looking = (facing: (t: number) => number) => ({ ...runner, facing: runner.t.map(facing) });
  const headingOf = (logged: ReplayTrack, deaths: ReplayDeath[] = []) => motionOf(logged, deaths, clips, 1).headingAt;
  /** How far it is from facing `angle`, whole turns aside. */
  const offFrom = (angle: number, heading: number) => Math.abs(Math.atan2(Math.sin(heading - angle), Math.cos(heading - angle)));

  it('gets there gradually and the short way round, though the log turns it at once', () => {
    const headingAt = headingOf(looking((t) => (t < 2000 ? 3 : 4 - 2 * Math.PI)));
    const headings = Array.from({ length: 101 }, (_, i) => headingAt(1000 + i * 20));
    const turns = headings.slice(1).map((heading, i) => heading - headings[i]);

    expect(offFrom(3, headings[0])).toBeCloseTo(0);
    expect(offFrom(4, headings[100])).toBeCloseTo(0);
    expect(Math.min(...turns)).toBeGreaterThan(-1e-6);
    expect(Math.max(...turns)).toBeLessThan(0.15);
  });

  it('is the way it runs, and where it looks once it stands', () => {
    for (const side of [QUARTER, -QUARTER, 0.8]) {
      const headingAt = headingOf(looking(() => side));

      expect(offFrom(0, headingAt(7500))).toBeCloseTo(0);
      for (const t of [3000, 12_000]) expect(offFrom(side, headingAt(t))).toBeCloseTo(0);
    }
  });

  it('is away from where it goes when it backs off, with the steps in reverse', () => {
    const { poseAt, headingAt } = motionOf(looking(() => Math.PI - 0.7), [], clips, 1);
    const at = (t: number) => poseAt(t, null).now;

    expect(offFrom(Math.PI, headingAt(7500))).toBeCloseTo(0);
    expect(at(7300).movement).not.toBe('stand');
    expect((at(7300).atMs - at(7320).atMs + 1000) % 1000).toBeLessThan(100);
  });

  it('stays as it was when it died', () => {
    const headingAt = headingOf(looking((t) => (t < 8000 ? QUARTER : 3)), [{ ...died, t: 7000, until: 16_000 }]);

    expect([7000, 9000, 15_900].map((t) => offFrom(0, headingAt(t)))).toEqual([expect.closeTo(0), expect.closeTo(0), expect.closeTo(0)]);
    expect(offFrom(3, headingAt(16_000))).toBeCloseTo(0);
  });
});

describe('who falls at the end of a kill', () => {
  const boss = (current: number[], kind = 'boss') =>
    ({ unit: { kind }, health: { actor: 1, t: current.map((_, i) => i), current, max: current.map(() => 1000) } }) as unknown as StageUnit;

  it('is a boss at its last health, not one that fled', () => {
    expect(fallsAtTheEnd(boss([900, 1]))).toBe(true);
    expect(fallsAtTheEnd(boss([900, 360]))).toBe(false);
    expect(fallsAtTheEnd(boss([900, 1], 'add'))).toBe(false);
  });
});
