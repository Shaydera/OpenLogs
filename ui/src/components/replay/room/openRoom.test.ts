import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReplayDeath } from '../../../api/types';
import { figureFixture } from '../../../test/figureFixture';
import { replayFixture } from '../../../test/replayFixture';
import { type StageIndex, indexStage, placeUnit } from '../stageDraw';
import { type RoomFrame, type RoomOptions, openRoom } from './openRoom';
import type { RoomScene } from './roomScene';

const BOSS = 10;
const answers = vi.hoisted(() => new Map<string, () => Promise<ArrayBuffer>>());
const downloaded = async () => new ArrayBuffer(0);
const scene = { loading: false, addModel: vi.fn(), render: vi.fn<RoomScene['render']>(), dispose: vi.fn() };
vi.mock('./roomScene', () => ({ roomScene: () => scene }));
vi.mock('./roomFile', async (importOriginal) => ({ ...(await importOriginal<typeof import('./roomFile')>()), loadPacked: (file: string) => answers.get(file)!(), readRoom: () => [] }));
vi.mock('./figureFile', () => ({ readFigure: () => figureFixture }));

const index = indexStage(replayFixture, null);
const frameAt = (t: number, fallenForMs: number | null = null): RoomFrame => ({
  w: 800,
  h: 600,
  ratio: 1,
  t,
  units: index.units.flatMap((stage) => {
    const at = placeUnit(stage, t);
    return at ? [{ stage, at }] : [];
  }),
  fallenForMs,
});
const shownFigures = () => scene.render.mock.lastCall![1];

const leaving = { current: new AbortController() };
const open = (options: Partial<RoomOptions> = {}) =>
  openRoom({
    room: { file: 'a.room', raid: 1, centre: [100, 200], floor: 0, radius: 80 },
    masks: [],
    models: { 250075: { file: 'gorvath.model', scale: 2 } },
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
    expect(falling.longestFallMs).toBe(3000);

    scene.render.mockClear();
    for (const fallenForMs of [2000, 5000, 9000]) falling.render({ ...frameAt(1000, fallenForMs), units: [{ stage: dying, at }] });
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
