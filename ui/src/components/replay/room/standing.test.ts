import { describe, expect, it } from 'vitest';
import type { ReplayTrack } from '../../../api/types';
import type { FloorMap } from './floorMap';
import { standing } from './standing';

const PLAYER = 1;
const BOSS = 2;

/** A floor at 3 with a hole at 5 < x < 10, 30 yd deep. */
const floor: FloorMap = { heightAt: (x) => (x > 5 && x < 10 ? -30 : 3) };
const room = { centre: [1000, 2000] as [number, number] };
const track = (actor: number, xs: number[]): ReplayTrack => ({
  actor,
  t: xs.map((_, i) => i * 1000),
  x: xs.map((x) => 1000 + x),
  y: xs.map(() => 2000),
  facing: xs.map(() => 0),
  map: xs.map(() => 1),
});
const over = (x: number): [number, number] => [1000 + x, 2000];

describe('standing', () => {
  it('a unit crossing a hole keeps its height, one that starts below stays there', () => {
    const { heightOf } = standing([track(PLAYER, [0, 7, 12]), track(BOSS, [7, 8, 8])], room, floor, new Set([PLAYER]));

    expect(heightOf(PLAYER, 1000, ...over(7))).toBe(3);
    expect(heightOf(PLAYER, 2000, ...over(12))).toBe(3);
    expect(heightOf(BOSS, 1000, ...over(8))).toBe(-30);
  });

  it('a unit that climbs out of a hole stands on the floor above from there on', () => {
    const { heightOf } = standing([track(BOSS, [8, 8, 12, 12, 12, 12, 12])], room, floor, new Set());

    expect(heightOf(BOSS, 1000, ...over(8))).toBe(-30);
    expect(heightOf(BOSS, 2000, ...over(12))).toBe(3);
    expect(heightOf(BOSS, 6000, ...over(12))).toBe(3);
  });

  it('a gap in the log neither drops a unit into a hole nor lifts it out', () => {
    const gap = (xs: number[], t: number[]) => ({ ...track(PLAYER, xs), t });
    const crossing = standing([gap([0, 7, 12], [0, 1000, 11_000])], room, floor, new Set([PLAYER]));
    expect(crossing.heightOf(PLAYER, 5000, ...over(7))).toBe(3);

    const climbing = standing([gap([8, 8, 12, 12, 12], [0, 1000, 11_000, 13_000, 15_000])], room, floor, new Set([PLAYER]));
    expect(climbing.heightOf(PLAYER, 10_000, ...over(8))).toBe(-30);
    expect(climbing.heightOf(PLAYER, 11_000, ...over(12))).toBe(3);
  });

  it('heights do not depend on how the time was reached', () => {
    const { heightOf } = standing([track(PLAYER, [0, 7, 12])], room, floor, new Set([PLAYER]));
    const first = heightOf(PLAYER, 1000, ...over(7));

    heightOf(PLAYER, 0, ...over(0));
    heightOf(PLAYER, 2000, ...over(12));
    expect(heightOf(PLAYER, 1000, ...over(7))).toBe(first);
  });

  it("the level is the floor under the players, not under the room's centre", () => {
    const holeInTheMiddle: FloorMap = { heightAt: (x) => (Math.abs(x) < 5 ? -30 : 4) };

    expect(standing([track(PLAYER, [20, 21, 22]), track(BOSS, [0, 0, 0, 0, 0])], room, holeInTheMiddle, new Set([PLAYER])).level).toBe(4);
  });
});
