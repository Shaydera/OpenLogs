import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReplayDeath } from '../../../api/types';
import { figureFixture } from '../../../test/figureFixture';
import { replayFixture } from '../../../test/replayFixture';
import { type StageIndex, indexStage, placeUnit, withUnits } from '../stageDraw';
import { type RoomFrame, type RoomOptions, openRoom } from './openRoom';
import type { RoomScene } from './roomScene';

const [PLAYER, OTHER_PLAYER, BOSS] = [1, 2, 10];
const answers = vi.hoisted(() => new Map<string, () => Promise<ArrayBuffer>>());
const downloaded = async () => new ArrayBuffer(0);
const scene = { loading: false, addModel: vi.fn(), render: vi.fn<RoomScene['render']>(), dispose: vi.fn() };
vi.mock('./roomScene', () => ({ roomScene: () => scene }));
vi.mock('./roomFile', async (importOriginal) => ({ ...(await importOriginal<typeof import('./roomFile')>()), loadPacked: (file: string) => answers.get(file)!(), readRoom: () => ({ meshes: [], floor: null }) }));
vi.mock('./figureFile', () => ({ readFigure: () => figureFixture }));

const index = indexStage(replayFixture, null);
const frameAt = (t: number, endedForMs: number | null = null): RoomFrame => ({
  w: 800,
  h: 600,
  ratio: 1,
  t,
  units: index.units.flatMap((stage) => {
    const at = placeUnit(stage, t);
    return at ? [{ stage, at }] : [];
  }),
  endedForMs,
  isKill: true,
});
const shownFigures = () => scene.render.mock.lastCall![1];

const leaving = { current: new AbortController() };
const open = (options: Partial<RoomOptions> = {}) =>
  openRoom({
    room: { file: 'a.room', raid: 1, centre: [100, 200], floor: 0, radius: 80 },
    masks: [],
    models: { 250075: { file: 'gorvath.model', scale: 2 } },
    players: {},
    index,
    onChange: vi.fn(),
    onLost: vi.fn(),
    signal: leaving.current.signal,
    ...options,
  });

beforeEach(() => {
  leaving.current = new AbortController();
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ getExtension: () => null } as never);
  answers.set('a.room', downloaded).set('gorvath.model', downloaded);
});
afterEach(() => {
  vi.restoreAllMocks();
  for (const mock of [scene.addModel, scene.render, scene.dispose]) mock.mockClear();
});

describe('the bosses of a room', () => {
  it('stand in it as their models once those are there', async () => {
    let arrive = (_: ArrayBuffer) => {};
    answers.set('gorvath.model', () => new Promise((resolve) => (arrive = resolve)));
    const changed = vi.fn();
    const room = await open({ onChange: changed });
    room.render(frameAt(500));
    expect(room.bodyOf(BOSS)).toBeNull();
    expect(shownFigures()).toEqual([]);

    arrive(new ArrayBuffer(0));
    await vi.waitFor(() => expect(changed).toHaveBeenCalled());
    room.render(frameAt(500));
    expect(room.bodyOf(BOSS)?.heightYd).toBeCloseTo(8, 1);
    expect(shownFigures()).toMatchObject([{ actor: BOSS, dead: false }]);
  });

  it('are at least five yards tall', async () => {
    const room = await open({ models: { 250075: { file: 'gorvath.model', scale: 0.5 } } });
    await vi.waitFor(() => expect(room.bodyOf(BOSS)?.heightYd).toBeCloseTo(5, 1));
  });

  it('keep their portraits when a model does not load', async () => {
    answers.set('gorvath.model', () => Promise.reject(new Error('HTTP 404')));
    const room = await open();
    await new Promise((resolve) => setTimeout(resolve));
    room.render(frameAt(500));

    expect(room.bodyOf(BOSS)).toBeNull();
    expect(shownFigures()).toEqual([]);
  });

  it('keep their portraits when a model cannot be drawn', async () => {
    scene.addModel.mockImplementationOnce(() => {
      throw new Error('broken');
    });
    const room = await open();
    await vi.waitFor(() => expect(scene.addModel).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve));

    expect(room.bodyOf(BOSS)).toBeNull();
  });

  it('are not added to a room that was left while they loaded', async () => {
    let arrive = (_: ArrayBuffer) => {};
    answers.set('gorvath.model', () => new Promise((resolve) => (arrive = resolve)));
    await open();
    leaving.current.abort();
    arrive(new ArrayBuffer(0));
    await new Promise((resolve) => setTimeout(resolve));

    expect(scene.addModel).not.toHaveBeenCalled();
  });

  it('are drawn again only when the moment or the view changes', async () => {
    const room = await open();
    await vi.waitFor(() => expect(room.bodyOf(BOSS)).not.toBeNull());
    for (const t of [500, 500, 500, 700]) room.render(frameAt(t));

    expect(scene.render).toHaveBeenCalledTimes(2);
  });

  it('lie there for a while after a fall that takes long', async () => {
    const died = { actor: BOSS, t: 900, until: null } as ReplayDeath;
    const logged = { actor: BOSS, t: [0, 900], x: [100, 100], y: [200, 200], facing: [0, 0], map: [0, 0] };
    const dying = indexStage({ ...replayFixture, deaths: [died], tracks: [logged], health: [] }, null);
    const room = await open({ index: dying });
    await vi.waitFor(() => expect(room.bodyOf(BOSS)).not.toBeNull());
    const isThere = (shown: StageIndex, t: number) => placeUnit(shown.byActor.get(BOSS)!, t) !== null;

    expect([5900, 5901].map((t) => isThere(dying, t))).toEqual([true, false]);
    expect([5901, 8900, 8901].map((t) => isThere(room.index, t))).toEqual([true, true, false]);
  });

  it('fall at the end of a kill only if they were about to die', async () => {
    const health = { actor: BOSS, t: [0], current: [5], max: [1000] };
    const dying = indexStage({ ...replayFixture, health: [health] }, null).units.find(({ unit }) => unit.actor === BOSS)!;
    const at = placeUnit(dying, 1000)!;
    const falling = await open({ index: { ...index, units: [dying] } });
    await vi.waitFor(() => expect(falling.bodyOf(BOSS)).not.toBeNull());
    falling.render({ ...frameAt(1000, Infinity), units: [{ stage: dying, at }] });
    expect(shownFigures()[0].dead).toBe(true);
    falling.render({ ...frameAt(1000, Infinity), isKill: false, units: [{ stage: dying, at }] });
    expect(shownFigures()[0].dead).toBe(false);
    expect(falling.longestFallMs).toBe(3000);

    scene.render.mockClear();
    for (const endedForMs of [2000, 5000, 9000]) falling.render({ ...frameAt(1000, endedForMs), units: [{ stage: dying, at }] });
    expect(scene.render).toHaveBeenCalledTimes(2);

    const died = { actor: BOSS, t: 900, until: null } as ReplayDeath;
    const dead = indexStage({ ...replayFixture, deaths: [died] }, null).units.find(({ unit }) => unit.actor === BOSS)!;
    const lying = await open({ index: { ...index, units: [dead] } });
    await vi.waitFor(() => expect(lying.bodyOf(BOSS)).not.toBeNull());
    expect(lying.longestFallMs).toBe(3000);

    const standing = await open();
    await vi.waitFor(() => expect(standing.bodyOf(BOSS)).not.toBeNull());
    standing.render(frameAt(1000, Infinity));
    expect(shownFigures()[0].dead).toBe(false);
  });
});

describe('the players of a room', () => {
  const PALADIN = 2;
  const players = { [PALADIN]: { file: 'paladin.model', scale: 0.5 } };
  const paladins = (deaths: Partial<ReplayDeath>[]) =>
    indexStage(
      {
        ...replayFixture,
        units: replayFixture.units.map((unit) => ({ ...unit, classId: unit.kind === 'player' ? PALADIN : null })),
        tracks: [PLAYER, OTHER_PLAYER].map((actor) => ({ actor, t: [0, 1000], x: [100, 100], y: [200, 200], facing: [0, 0], map: [0, 0] })),
        deaths: deaths as ReplayDeath[],
      },
      null,
    );
  const framed = (shown: StageIndex, t: number): RoomFrame => ({ ...frameAt(t), units: shown.units.map((stage) => ({ stage, at: placeUnit(stage, t)! })) });
  const heightOfFeet = (bones: Float32Array) => bones[11];

  beforeEach(() => {
    answers.set('paladin.model', downloaded);
  });

  it('stand in it as the figure of their class, in its true size', async () => {
    const room = await open({ players, models: { 250075: { file: 'paladin.model', scale: 0.5 } } });
    await vi.waitFor(() => expect(room.bodyOf(BOSS)).not.toBeNull());

    expect(room.bodyOf(PLAYER)?.heightYd).toBeCloseTo(2, 1);
    expect(room.bodyOf(BOSS)?.heightYd).toBeCloseTo(5, 1);
  });

  it('of one class share the download but not the pose', async () => {
    const download = vi.fn(downloaded);
    answers.set('paladin.model', download);
    const shown = paladins([{ actor: OTHER_PLAYER, t: 100, until: null }]);
    const room = await open({ players, index: shown });
    await vi.waitFor(() => expect(room.bodyOf(OTHER_PLAYER)).not.toBeNull());
    room.render(framed(shown, 900));

    expect(download).toHaveBeenCalledTimes(1);
    expect(shownFigures().map(({ actor, dead, bones }) => [actor, dead, heightOfFeet(bones)])).toEqual([
      [PLAYER, false, 0],
      [OTHER_PLAYER, true, -0.5],
    ]);
  });

  it('stand again once they are brought back, also when the replay jumps', async () => {
    const shown = paladins([{ actor: PLAYER, t: 100, until: 600 }]);
    const room = await open({ players, index: shown });
    await vi.waitFor(() => expect(room.bodyOf(PLAYER)).not.toBeNull());
    const at = (t: number) => {
      room.render(framed(shown, t));
      const [{ dead, bones }] = shownFigures();
      return [dead, heightOfFeet(bones)];
    };

    expect([500, 700, 500].map(at)).toEqual([
      [true, -0.5],
      [false, 0],
      [true, -0.5],
    ]);
  });

  it('finish their fall after the end of a wipe', async () => {
    const shown = paladins([{ actor: PLAYER, t: 900, until: null }]);
    const room = await open({ players, index: shown });
    await vi.waitFor(() => expect(room.bodyOf(PLAYER)).not.toBeNull());
    const feetAfter = (endedForMs: number) => {
      room.render({ ...framed(shown, 1000), endedForMs, isKill: false });
      return heightOfFeet(shownFigures()[0].bones);
    };

    expect(feetAfter(0)).toBeCloseTo(-0.2);
    expect(feetAfter(Infinity)).toBeCloseTo(-0.5);
  });

  it('turn to where they run, not to where they look', async () => {
    const shown = paladins([]);
    const [runner] = shown.units;
    const t = Array.from({ length: 41 }, (_, i) => i * 50);
    const sideways = { ...runner, track: { ...runner.track, t, x: t.map((ms) => 100 + ms * 0.007), y: t.map(() => 200), facing: t.map(() => Math.PI / 2), map: t.map(() => 0) } };
    const room = await open({ players, index: withUnits(shown, [sideways]) });
    await vi.waitFor(() => expect(room.bodyOf(PLAYER)).not.toBeNull());
    room.render({ ...frameAt(1000), units: [{ stage: sideways, at: placeUnit(sideways, 1000)! }] });
    const [north, , , , west] = shownFigures()[0].bones;

    expect([north, west]).toEqual([expect.closeTo(0.5), expect.closeTo(0)]);
    expect(room.bodyOf(PLAYER)!.headingAt(1000)).toBeCloseTo(0);
  });

  it('keep their icons when no figure is listed for their class', async () => {
    const room = await open({ players: { 5: players[PALADIN] } });
    await vi.waitFor(() => expect(room.bodyOf(BOSS)).not.toBeNull());

    expect(room.bodyOf(PLAYER)).toBeNull();
  });
});
