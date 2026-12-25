/** Playback cannot come further than this between two frames; whatever did has jumped. */
const LONGEST_FRAME_MS = 1000;

interface ReplayMoment {
  now: number;
  playing: boolean;
  /** Whether the pull is a kill. */
  kill: boolean;
}

/**
 * Asked with every frame and the time on the wall, tells for how long a replay has been at the end of a kill: `Infinity` after
 * a jump there, `null` anywhere else.
 */
export function killEnd(endMs: number): (moment: ReplayMoment, wallMs: number) => number | null {
  let arrivedAt: number | null = null;
  let previous: ReplayMoment | null = null;
  return (moment, wallMs) => {
    const cameByPlaying = previous !== null && previous.playing && moment.now - previous.now < LONGEST_FRAME_MS;
    previous = moment;
    if (!moment.kill || moment.now < endMs) {
      arrivedAt = null;
      return null;
    }
    arrivedAt ??= cameByPlaying ? wallMs : -Infinity;
    return wallMs - arrivedAt;
  };
}
