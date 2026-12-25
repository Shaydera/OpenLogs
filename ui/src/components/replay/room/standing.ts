import type { RaidRoom, ReplayTrack } from '../../../api/types';
import { sampleAt } from '../playback';
import type { FloorMap } from './floorMap';

/** A floor further away than this from where a unit was is a hole it crosses or a ledge above it, unless it stays there. */
const MAX_STEP_YD = 14;
const STAYS_MS = 3000;

export interface Standing {
  /** The height in the room of a unit that is at world point (`x`, `y`) at `t`. */
  heightOf(actor: number, t: number, x: number, y: number): number;
  /** The height the fight takes place at. */
  level: number;
}

/** How high the units stand, which the log does not say. */
export function standing(tracks: ReplayTrack[], { centre }: Pick<RaidRoom, 'centre'>, floor: FloorMap, players: ReadonlySet<number>): Standing {
  const floorNear = (x: number, y: number, height: number): number => {
    const found = floor.heightAt(x - centre[0], y - centre[1]);
    return found === null || Math.abs(found - height) > MAX_STEP_YD ? height : found;
  };

  const walked = new Map(
    tracks.map(({ actor, t, x, y }) => {
      const floors = x.map((_, i) => floor.heightAt(x[i] - centre[0], y[i] - centre[1]));
      const isFar = (i: number, height: number) => Math.abs((floors[i] ?? height) - height) > MAX_STEP_YD;
      const staysFar = (from: number, height: number) => {
        let last = from;
        while (last + 1 < t.length && isFar(last + 1, height) && t[last] - t[from] < STAYS_MS) last++;
        return t[last] - t[from] >= STAYS_MS;
      };
      let height = floors[0] ?? 0;
      const heights = floors.map((found, i) => {
        if (found !== null && (!isFar(i, height) || staysFar(i, height))) height = found;
        return height;
      });
      return [actor, { t, heights }];
    }),
  );
  const playerHeights = [...walked].flatMap(([actor, { heights }]) => (players.has(actor) ? heights : [])).sort((a, b) => a - b);

  return {
    level: playerHeights[playerHeights.length >> 1] ?? 0,
    heightOf(actor, t, x, y) {
      const track = walked.get(actor);
      if (!track || track.heights.length === 0) return 0;
      const { i, share } = sampleAt(track.t, t) ?? { i: 0, share: 0 };
      const height = track.heights[i];
      return floorNear(x, y, share === 0 ? height : height + (track.heights[i + 1] - height) * share);
    },
  };
}
