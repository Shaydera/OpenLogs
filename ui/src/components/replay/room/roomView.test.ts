import { describe, expect, it } from 'vitest';
import type { ReplayTrack } from '../../../api/types';
import { replayFixture } from '../../../test/replayFixture';
import { indexStage } from '../stageDraw';
import type { FloorMap } from './floorMap';
import { type Body, roomCamera } from './roomView';

const W = 1200;
const H = 700;
const room = { file: '', raid: 0, centre: [100, 200] as [number, number], floor: 0, radius: 80 };
const flat: FloorMap = { heightAt: () => 0 };
const bossStage = indexStage(replayFixture, null).units.find(({ unit }) => unit.kind === 'boss')!;
const track = (actor: number, x: number, y: number): ReplayTrack => ({ actor, t: [0, 1000], x: [x, x], y: [y, y], facing: [0, 0], map: [1, 1] });

function camera(floor: FloorMap = flat, bodyOf = (_: number): Body | null => null) {
  const tracks = [track(1, 100, 200), track(2, 110, 205)];
  const opened = roomCamera(room, indexStage({ ...replayFixture, tracks }, null), floor, bodyOf);
  opened.resize(W, H);
  return opened;
}

const alive = (x: number, y: number) => ({ x, y, facing: 0, dead: false });
const north = () => 0;
const body = (part: Partial<Body>) => (): Body => ({ heightYd: 2, halfWidthYd: 0.5, ringYd: 1, lying: null, fallsAfterKill: false, headingAt: north, ...part });
const pointOf = ({ x, y }: { x: number; y: number }) => ({ x: expect.closeTo(x, 6), y: expect.closeTo(y, 6) });

/** The corners of the path a circle adds to the canvas. */
function corners(circle: { trace(ctx: CanvasRenderingContext2D): void }): [number, number][] {
  const points: [number, number][] = [];
  const add = (x: number, y: number) => points.push([x, y]);
  circle.trace({ moveTo: add, lineTo: add, closePath: () => {} } as unknown as CanvasRenderingContext2D);
  return points;
}

describe('roomCamera', () => {
  it('opens on where the players fought, not on where a few ran', () => {
    const run: ReplayTrack = { ...track(1, 0, 0), t: [...Array(40).keys()], x: Array(40).fill(130), y: Array(40).fill(230), facing: Array(40).fill(0), map: Array(40).fill(1) };
    run.x[39] = 60;
    const boss = track(10, 40, 140);
    const { orbit } = roomCamera(room, indexStage({ ...replayFixture, tracks: [run, boss] }, null), flat);

    expect(orbit.target.slice(0, 2)).toEqual([30, 30]);
  });

  it('shows the whole fight on a stage of any shape until the user moves the view', () => {
    const fought = [track(1, 60, 160), track(2, 140, 160), track(3, 60, 240), track(4, 140, 240)];
    const units = replayFixture.units.slice(0, 1).flatMap((unit) => fought.map(({ actor }) => ({ ...unit, actor })));
    const opened = roomCamera(room, indexStage({ ...replayFixture, units, tracks: fought }, null), flat);
    const cornersIn = (w: number, h: number) => {
      const view = opened.view(0);
      return fought.map(({ x, y }) => view.spot(x[0], y[0])).filter((spot) => spot && spot.x > 0 && spot.x < w && spot.y > 0 && spot.y < h).length;
    };

    opened.resize(1500, 800);
    expect(cornersIn(1500, 800)).toBe(4);
    opened.resize(480, 700);
    expect(cornersIn(480, 700)).toBe(4);

    opened.zoom(2, { x: 240, y: 350 });
    const chosen = opened.orbit;
    opened.resize(900, 700);
    expect(opened.orbit).toEqual(chosen);
    opened.fit();
    expect(cornersIn(900, 700)).toBe(4);
  });

  it('floats the icons above where the units stand', () => {
    const { stage, at } = { stage: indexStage(replayFixture, null).units[0], at: alive(100, 200) };
    const spot = camera().view(0).unit(stage, at);

    expect(Math.abs((spot?.foot?.x ?? NaN) - (spot?.x ?? NaN))).toBeLessThan(5);
    expect(spot?.y).toBeLessThan(spot?.foot?.y ?? NaN);
  });

  it('a tall boss keeps its name near the floor, a small one above its head', () => {
    const stage = bossStage;
    const spotOf = (heightYd: number) => camera(flat, body({ heightYd, halfWidthYd: 3, ringYd: 3 })).view(0).unit(stage, alive(100, 200))!;

    expect(spotOf(40).y).toBe(spotOf(15).y);
    expect(spotOf(40).body!.to.y).toBeLessThan(spotOf(15).body!.to.y);
    expect(spotOf(6).y).toBeGreaterThan(spotOf(15).y);
    expect(spotOf(6).body!.to.y).toBe(spotOf(6).y);
  });

  it.each([
    { casts: false, plateAbovePx: 41 },
    { casts: true, plateAbovePx: 59 },
  ])('the name of a tall boss slides down its body when the viewer comes close, casts: $casts', ({ casts, plateAbovePx }) => {
    const stage = bossStage;
    const near = camera(flat, body({ heightYd: 40, halfWidthYd: 3, ringYd: 3 }));
    near.centre(stage, { x: 100, y: 200 }, 0);
    const spotNow = () => near.view(0, { killIsOver: false, casts }).unit(stage, alive(100, 200));
    let previous = spotNow()!.y;
    while (near.zoom(1.1, { x: W / 2, y: H / 2 })) {
      const spot = spotNow();

      expect(spot?.y).toBeGreaterThan(plateAbovePx);
      expect(spot?.y).toBeLessThan(spot!.foot!.y);
      expect(Math.abs(spot!.y - previous)).toBeLessThan(80);
      previous = spot!.y;
    }
  });

  it('the name of a player stays above the head, wherever that is on the stage', () => {
    const [stage] = indexStage(replayFixture, null).units;
    const near = camera(flat, body({}));
    while (near.view(0).unit(stage, alive(130, 200))!.y >= 40) near.zoom(1.1, { x: W / 2, y: H });
    const heads = Array.from({ length: 121 }, (_, i) => near.view(0).unit(stage, alive(100 + i / 4, 200))!);

    for (const { y, body } of heads) expect(y).toBe(body!.to.y);
  });

  it('a dead unit covers the floor it lies on', () => {
    const lying = { from: [-3, 0], to: [1, 0], halfWidthYd: 0.5 } as const;
    const view = camera(flat, body({ lying, headingAt: () => Math.PI / 2 })).view(0);
    const { from, to } = view.unit(bossStage, { ...alive(100, 200), dead: true })!.body!;

    expect(from).toMatchObject(pointOf(view.spot(100, 197)!));
    expect(to).toMatchObject(pointOf(view.spot(100, 201)!));
  });

  it('a boss that falls after a kill has fallen and covers the floor from then on', () => {
    const lying = { from: [-3, 0], to: [1, 0], halfWidthYd: 0.5 } as const;
    const lies = (fallsAfterKill: boolean, killIsOver: boolean) => {
      const view = camera(flat, body({ lying, fallsAfterKill })).view(0, { killIsOver, casts: false });
      const { from, fallen } = view.unit(bossStage, alive(100, 200))!.body!;
      return { fallen, onFloor: Math.hypot(from.x - view.spot(97, 200)!.x, from.y - view.spot(97, 200)!.y) < 1e-6 };
    };
    const stands = { fallen: false, onFloor: false };

    expect([lies(true, true), lies(true, false), lies(false, true)]).toEqual([{ fallen: true, onFloor: true }, stands, stands]);
  });

  it('an arrow in front of the ring of a figure points where the log says it looks', () => {
    const view = camera(flat, body({})).view(0);
    const [tip, ...base] = view.unit(bossStage, { ...alive(100, 200), facing: Math.PI / 2 })!.body!.arrow!;
    const [ring, west] = [view.spot(100, 201)!, view.spot(100, 210)!];

    expect((tip[1] - ring.y) / (tip[0] - ring.x)).toBeCloseTo((west.y - ring.y) / (west.x - ring.x));
    for (const [x] of base) {
      expect(x).toBeLessThan(ring.x);
      expect(x).toBeGreaterThan(tip[0]);
    }
  });

  it('a spot behind the viewer is nowhere', () => {
    const near = camera();
    for (let i = 0; i < 40; i++) near.zoom(1.3, { x: W / 2, y: H / 2 });
    const view = near.view(0);

    expect(view.spot(20, 200)).toBeNull();
    expect(view.circle(20, 200, 3)).toBeNull();
  });

  it('a circle that reaches behind the viewer stays in front of it', () => {
    const near = camera();
    for (let i = 0; i < 40; i++) near.zoom(1.3, { x: W / 2, y: H / 2 });
    const circle = near.view(0).circle(105, 202, 60);
    if (!circle) throw new Error('the circle is around the viewer');

    // Its far side is up, so nothing of it may show above the horizon.
    const horizon = near.view(0).spot(100_000, 200)?.y ?? NaN;
    for (const [x, y] of corners(circle)) {
      expect(Number.isFinite(x)).toBe(true);
      expect(y).toBeGreaterThan(horizon);
    }
    expect(circle.bottom).toBeGreaterThan(H);
  });

  it('a circle lies on the floor, but does not drop into a hole', () => {
    const slope = camera({ heightAt: (x) => (x > 12 ? 2 : x < -12 ? -40 : 0) }).view(0).circle(100, 200, 14);
    const level = camera().view(0).circle(100, 200, 14);
    if (!slope || !level) throw new Error('both are in view');

    expect(slope.top).toBeLessThan(level.top);
    expect(slope.bottom).toBeCloseTo(level.bottom, 1);
  });

  it('turning keeps a followed unit in the middle, moving takes the view away', () => {
    const view = camera();
    expect(view.drags).toEqual({ main: 'turns', secondary: 'moves' });
    const { units } = indexStage({ ...replayFixture, tracks: [track(1, 130, 220)] }, null);
    const turn = view.drag({ x: 0, y: 0 }, 'main');
    view.centre(units[0], { x: 130, y: 220 }, 0);
    turn({ x: 200, y: 0 });

    const spot = view.view(0).spot(130, 220);
    expect(spot?.x).toBeCloseTo(W / 2, 0);
    expect(spot?.y).toBeCloseTo(H / 2, 0);
  });
});
