import { describe, expect, it } from 'vitest';
import { replayEnd } from './replayEnd';

const END = 300_000;

describe('how long ago a replay ended', () => {
  it('counts on from the moment playback arrives there', () => {
    const since = replayEnd(END);
    expect(since({ now: END - 20, playing: true }, 1000)).toBeNull();
    expect(since({ now: END, playing: false }, 1016)).toBe(0);
    expect(since({ now: END, playing: false }, 1516)).toBe(500);
  });

  it('is long ago after a jump there, also from a running replay', () => {
    expect(replayEnd(END)({ now: END, playing: false }, 1000)).toBe(Infinity);

    const since = replayEnd(END);
    since({ now: 10_000, playing: true }, 1000);
    expect(since({ now: END, playing: true }, 1016)).toBe(Infinity);
  });

  it('is forgotten when the replay goes back', () => {
    const since = replayEnd(END);
    since({ now: END, playing: false }, 1000);
    expect(since({ now: END - 5000, playing: false }, 1100)).toBeNull();
  });
});
