import { describe, expect, it } from 'vitest';
import { killEnd } from './killEnd';

const END = 300_000;

describe('how long ago a kill ended', () => {
  it('counts on from the moment playback arrives there', () => {
    const since = killEnd(END);
    expect(since({ now: END - 20, playing: true, kill: true }, 1000)).toBeNull();
    expect(since({ now: END, playing: false, kill: true }, 1016)).toBe(0);
    expect(since({ now: END, playing: false, kill: true }, 1516)).toBe(500);
  });

  it('is long ago after a jump there, also from a running replay', () => {
    expect(killEnd(END)({ now: END, playing: false, kill: true }, 1000)).toBe(Infinity);

    const since = killEnd(END);
    since({ now: 10_000, playing: true, kill: true }, 1000);
    expect(since({ now: END, playing: true, kill: true }, 1016)).toBe(Infinity);
  });

  it('is forgotten when the replay goes back, and does not exist after a wipe', () => {
    const since = killEnd(END);
    since({ now: END, playing: false, kill: true }, 1000);
    expect(since({ now: END - 5000, playing: false, kill: true }, 1100)).toBeNull();
    expect(since({ now: END, playing: false, kill: false }, 1200)).toBeNull();
  });
});
