import { describe, expect, it } from 'vitest';
import type { EffectAnchor, ReplayCast, ReplayData, ReplayTrack } from '../../api/types';
import { formatSeconds } from '../../i18n/format';
import { type ReplayLayers, initialState } from '../../store';
import { replayFixture } from '../../test/replayFixture';
import type { EffectState } from './effects';
import { type FlatGround, drawFlatGround, mapArtOnScreen } from './flatGround';
import { nameplates } from './room/nameplates';
import type { StageColors } from './stageColors';
import { type DrawnPlates, HUD_CAPTION_ROW_PX, type PlacedUnit, type StageFrame, type StageIndex, drawStage, effectLabelAt, effectsOnStage, hitUnit, indexStage, placeUnits } from './stageDraw';
import { type ScreenPoint, flatView } from './stageView';

const SHOWN_FLOOR = 2001;
const OTHER_FLOOR = 2002;

const still = (actor: number, x: number, y: number, map = SHOWN_FLOOR): ReplayTrack => ({ actor, t: [0, 1_000], x: [x, x], y: [y, y], facing: [0, 0], map: [map, map] });
const filters = { ...initialState().replay.filters, hidden: [] };
const CAM = { cx: 100, cy: 200, scale: 5 };
const VIEW = flatView(CAM, 640, 480);
const COLORS = { effects: {}, markers: {}, classes: {} } as StageColors;

const frameOf = (index: StageIndex): StageFrame => ({
  view: VIEW,
  t: 500,
  colors: COLORS,
  index,
  placed: [],
  layers: initialState().replay.layers,
  selected: null,
  highlight: null,
  hover: null,
  effects: [],
  selectedEffect: null,
  image: () => null,
  drawPlates: null,
});

const groundOf = (ground: Partial<FlatGround>): FlatGround => ({ cam: CAM, w: 640, h: 480, colors: COLORS, layers: initialState().replay.layers, mapImages: [], ...ground });

function drawn(draw: (ctx: CanvasRenderingContext2D) => void): { name: string; args: unknown[] }[] {
  const calls: { name: string; args: unknown[] }[] = [];
  const record =
    (name: PropertyKey) =>
    (...args: unknown[]) => {
      calls.push({ name: String(name), args });
      return name === 'measureText' ? { width: 6 * String(args[0]).length } : undefined;
    };
  const ctx = new Proxy({} as Record<PropertyKey, unknown>, { get: (target, name) => (name in target ? target[name] : record(name)) });
  draw(ctx as unknown as CanvasRenderingContext2D);
  return calls;
}

const effectState = (anchor: EffectAnchor): EffectState => ({
  effect: {
    name: 'Verdant Hymn',
    spellId: 7001,
    caster: 2,
    anchor,
    radiusYd: 10,
    startMs: 0,
    endMs: 10_000,
    estimated: false,
    kind: 'beneficial',
    category: 'heal',
    tickWindowMs: 3000,
    affected: [],
  },
  center: anchor.type === 'ground' ? { x: anchor.x, y: anchor.y, stale: false } : { x: 0, y: 0, stale: false },
  affected: [],
  missing: [],
});

describe('effect labels', () => {
  it('sit above their circle', () => {
    expect(effectLabelAt({ left: 200, right: 400, top: 200, bottom: 400 }, 80, 640, 480)).toEqual([300, 194]);
  });

  it('stay on the stage, below the HUD captions, when the circle reaches its edges', () => {
    const [x, bottom] = effectLabelAt({ left: -180, right: 220, top: -140, bottom: 260 }, 80, 640, 480);
    expect(x - 40).toBeGreaterThanOrEqual(0);
    expect(bottom - 12).toBeGreaterThanOrEqual(HUD_CAPTION_ROW_PX);
  });
});

describe('units on the stage', () => {
  it('drop an enemy that stopped logging, while a silent player stays', () => {
    const data: ReplayData = {
      ...replayFixture,
      tracks: [
        { actor: 1, t: [0, 1_000], x: [100, 101], y: [200, 201], facing: [0, 0], map: [2001, 2001] },
        { actor: 11, t: [0, 1_000], x: [104, 104], y: [204, 204], facing: [0, 0], map: [2001, 2001] },
      ],
      health: [{ actor: 11, t: [0, 2_000], current: [500, 400], max: [500, 500] }],
    };
    const index = indexStage(data, null);
    const shown = (t: number) => placeUnits(index, t, filters, VIEW).placed.map((unit) => unit.stage.unit.actor);
    expect(shown(6_500)).toEqual([1, 11]);
    expect(shown(7_500)).toEqual([1]);
  });
});

describe('an unseen helper', () => {
  const data: ReplayData = {
    ...replayFixture,
    units: replayFixture.units.map((unit) => (unit.actor === 11 ? { ...unit, unseen: true } : unit)),
    tracks: [still(11, 100, 200), still(12, 101, 200)],
  };
  const index = indexStage(data, null);

  it('is not drawn, but its effects are', () => {
    const cast = effectState({ type: 'unit', actor: 11 });

    expect(placeUnits(index, 500, filters, VIEW).placed.map(({ stage }) => stage.unit.actor)).toEqual([12]);
    expect(effectsOnStage(index, [cast], 500)).toEqual([cast]);
  });
});

describe('the map image on the stage', () => {
  it('the map image sits north up and west left by its bounds', () => {
    const placement = mapArtOnScreen({ cx: 200, cy: 100, scale: 1 }, { minX: 0, maxX: 400, minY: 0, maxY: 200 }, 640, 480);

    expect(placement).toEqual({ origin: [220, 40], right: [200, 0], down: [0, 400] });
  });

  it('units on another floor are not drawn and are counted', () => {
    const data: ReplayData = {
      ...replayFixture,
      tracks: [still(1, 100, 200), still(2, 102, 202), still(3, 300, 400, OTHER_FLOOR), still(10, 105, 205, 0)],
    };
    const { placed, otherFloor } = placeUnits(indexStage(data, null), 500, filters, VIEW);

    expect(placed.map((unit) => unit.stage.unit.actor)).toEqual([1, 2, 10]);
    expect(otherFloor.map((stage) => stage.unit.actor)).toEqual([3]);
  });

  it('without art the grid is drawn even when the grid layer is off', () => {
    const art = { naturalWidth: 1024, naturalHeight: 1024 } as HTMLImageElement;
    const gridOff: ReplayLayers = { ...initialState().replay.layers, grid: false };
    const placedArt = { image: art, bounds: { minX: 0, maxX: 400, minY: 0, maxY: 400 } };
    const linesDrawn = (mapImages: FlatGround['mapImages'], layers: ReplayLayers) => drawn((ctx) => drawFlatGround(ctx, groundOf({ mapImages, layers }))).filter(({ name }) => name === 'lineTo').length;
    const scaleBarOnly = linesDrawn([placedArt], gridOff);

    expect(linesDrawn([], gridOff)).toBeGreaterThan(scaleBarOnly);
    expect(linesDrawn([placedArt], { ...gridOff, grid: true })).toBeGreaterThan(scaleBarOnly);
  });
});

describe('a map of several images', () => {
  it('is dimmed once, over all of them', () => {
    const image = { naturalWidth: 512, naturalHeight: 512 } as HTMLImageElement;
    const tile = (minX: number) => ({ image, bounds: { minX, maxX: minX + 500, minY: 0, maxY: 500 } });
    const calls = drawn((ctx) => drawFlatGround(ctx, groundOf({ mapImages: [tile(0), tile(-500)] }))).map(({ name }) => name);

    const veil = calls.indexOf('fillRect');
    expect(calls.slice(0, veil).filter((name) => name === 'drawImage')).toHaveLength(2);
    expect(calls.slice(veil).filter((name) => name === 'drawImage')).toEqual([]);
  });
});

describe('units on another floor', () => {
  const index = indexStage({ ...replayFixture, tracks: [still(1, 100, 200), still(2, 102, 202), still(3, 300, 400, OTHER_FLOOR)] }, null);

  it('a selected pet keeps its name where the others have nameplates', () => {
    const petIndex = indexStage({ ...replayFixture, tracks: [still(1, 100, 200), still(4, 104, 202)] }, null);
    const { placed } = placeUnits(petIndex, 500, { ...filters, pets: true }, VIEW);
    const namesDrawn = (selected: number | null) =>
      drawn((ctx) => drawStage(ctx, { ...frameOf(petIndex), placed, selected, drawPlates: () => ({ hit: () => null }) }))
        .filter(({ name, args }) => name === 'fillText' && args[0] === 'Bristlemane');

    expect(namesDrawn(4)).toHaveLength(1);
    expect(namesDrawn(null)).toHaveLength(0);
  });

  it('the tooltip gives no distance to a selected unit on another floor', () => {
    const [hovered] = placeUnits(index, 500, filters, VIEW).placed;
    const tooltipText = (selected: number) =>
      drawn((ctx) => drawStage(ctx, { ...frameOf(index), placed: [hovered], hover: hovered, selected }))
        .filter(({ name }) => name === 'fillText')
        .map(({ args }) => String(args[0]));

    expect(tooltipText(2).some((text) => text.includes('Miravel'))).toBe(true);
    expect(tooltipText(3).some((text) => text.includes('Orsek'))).toBe(false);
  });

  it('effects anchored to a unit on another floor are left off the stage', () => {
    const anchoredTo = (actor: number) => effectState({ type: 'unit', actor });
    const ground = effectState({ type: 'ground', x: 100, y: 200 });

    expect(effectsOnStage(index, [anchoredTo(1), anchoredTo(3), ground], 500)).toEqual([anchoredTo(1), ground]);
  });
});

describe('nameplates', () => {
  const [stands, passes] = [1, 2];
  const passedAt = (yards: number, depth = 0) => {
    const index = indexStage({ ...replayFixture, tracks: [still(stands, 100, 200), still(passes, 100, 200 + yards)] }, null);
    const placed = placeUnits(index, 500, filters, VIEW).placed.map((unit) => (unit.stage.unit.actor === passes ? { ...unit, depth } : unit));
    let plates: DrawnPlates | null = null;
    const calls = drawn((ctx) => (plates = drawStage(ctx, { ...frameOf(index), placed, drawPlates: nameplates() })));
    const namesAbove = placed.map(({ stage, sx, sy }) => {
      const [, x, y] = calls.find(({ name, args }) => name === 'fillText' && args[0] === stage.label)!.args as [string, number, number];
      return [x - sx, y - sy];
    });
    const { sx, sy } = placed.find((unit) => unit.stage.unit.actor === stands)!;
    return { namesAbove, onTop: plates!.hit({ x: sx, y: sy - 45 }) };
  };

  it('stay above their unit while others walk past', () => {
    const apart = passedAt(20).namesAbove;
    for (const yards of [6, 4, 2, 0, -2, -4, -6]) expect(passedAt(yards).namesAbove).toEqual(apart);
  });

  it('that overlap keep their order when the units change places', () => {
    expect(passedAt(0, 1).onTop).toBe(passedAt(0, -1).onTop);
  });
});

describe('a boss with a model', () => {
  const [player, boss] = [1, 10];
  const index = indexStage({ ...replayFixture, tracks: [still(player, 100, 200), still(boss, 100, 200)] }, null);
  const placedAt = (playerAt: { sx: number; sy: number }) =>
    placeUnits(index, 500, filters, VIEW).placed.map((unit) =>
      unit.stage.unit.actor === boss
        ? { ...unit, sx: 300, sy: 150, foot: { x: 300, y: 300, ring: null }, body: { from: { x: 300, y: 300 }, to: { x: 300, y: 50 }, halfWidth: 30, ringYd: 3, pxPerYard: 10, arrow: null, fallen: false } }
        : { ...unit, ...playerAt },
    );
  const picked = (at: { x: number; y: number }, playerAt = { sx: 0, sy: 0 }) => hitUnit(placedAt(playerAt), at.x, at.y)?.stage.unit.actor;

  it('shows no portrait', () => {
    const texts = (placed: ReturnType<typeof placedAt>) =>
      drawn((ctx) => drawStage(ctx, { ...frameOf(index), placed })).flatMap(({ name, args }) => (name === 'fillText' ? [args[0]] : []));
    const { monogram } = index.byActor.get(boss)!;

    expect(texts(placedAt({ sx: 0, sy: 0 }))).not.toContain(monogram);
    expect(texts(placedAt({ sx: 0, sy: 0 }).map((unit) => ({ ...unit, body: null })))).toContain(monogram);
  });

  it('is picked anywhere on its body, but not beside it', () => {
    expect([60, 200, 295].map((y) => picked({ x: 325, y }))).toEqual([boss, boss, boss]);
    expect(picked({ x: 340, y: 200 })).toBeUndefined();
  });

  it('leaves the click to a player in front of it', () => {
    expect(picked({ x: 305, y: 200 }, { sx: 310, sy: 205 })).toBe(player);
  });
});

describe('players with a figure', () => {
  const [left, right, boss] = [1, 2, 10];
  const index = indexStage({ ...replayFixture, tracks: [left, right, boss].map((actor) => still(actor, 100, 200)) }, null);
  const standing = (x: number, height: number, halfWidth: number) => ({
    sx: x,
    sy: 300 - height,
    foot: { x, y: 300, ring: null },
    body: { from: { x, y: 300 }, to: { x, y: 300 - height }, halfWidth, ringYd: 1, pxPerYard: 20, arrow: [[x, 330], [x - 5, 320], [x + 5, 320]] as ScreenPoint[], fallen: false },
  });
  const spots = { [left]: { ...standing(290, 40, 8), depth: 9 }, [right]: { ...standing(310, 40, 8), depth: 9 }, [boss]: { ...standing(300, 200, 60), depth: 1 } };
  const placed = placeUnits(index, 500, filters, VIEW).placed.map((unit) => ({ ...unit, ...spots[unit.stage.unit.actor] }));
  const picked = (x: number, y: number) => hitUnit(placed, x, y)?.stage.unit.actor;

  it('are picked before the boss they stand at, the nearer one first', () => {
    expect([picked(297, 280), picked(303, 280)]).toEqual([left, right]);
    expect(picked(300, 200)).toBe(boss);
  });

  it('cover those behind them', () => {
    const near = { ...standing(290, 300, 60), depth: 2 };
    const behind = placed.map((unit) => (unit.stage.unit.actor === left ? { ...unit, ...near } : unit));

    expect([hitUnit(behind, 312, 280), hitUnit(behind, 360, 280)].map((unit) => unit?.stage.unit.actor)).toEqual([left, boss]);
  });

  it('have the rings of effects on the ground around their feet', () => {
    const circles: number[] = [];
    const view = { ...VIEW, circle: (x: number, y: number, radiusYd: number) => (circles.push(x, y, radiusYd), VIEW.circle(x, y, radiusYd)) };
    const reached = { ...effectState({ type: 'ground', x: 0, y: 0 }), affected: [left] };
    const calls = drawn((ctx) => drawStage(ctx, { ...frameOf(index), view, placed, effects: [reached, { ...reached }] }));

    expect(circles.slice(6)).toEqual([100, 200, 1.4, 100, 200, 1.8]);
    expect(calls.filter(({ name, args }) => name === 'arc' && args[0] === 290)).toEqual([]);
  });

  it('have an arrow at their feet while facings are shown and they live', () => {
    const tips = (facing: boolean, dead: boolean) => {
      const layers = { ...initialState().replay.layers, facing };
      const units = placed.filter(({ stage }) => stage.unit.actor === left).map((unit) => ({ ...unit, dead }));
      return drawn((ctx) => drawStage(ctx, { ...frameOf(index), placed: units, layers })).filter(({ name, args }) => name === 'moveTo' && args[1] === 330).length;
    };

    expect([tips(true, false), tips(false, false), tips(true, true)]).toEqual([1, 0, 0]);
  });

  describe('with nameplates', () => {
    const spec = { naturalWidth: 64, naturalHeight: 64 } as HTMLImageElement;
    const { layers } = initialState().replay;
    const plated = (units: PlacedUnit[], { image = spec as HTMLImageElement | null, casts = [] as ReplayCast[], shown = layers } = {}) => {
      const casting = indexStage({ ...replayFixture, tracks: index.units.map(({ track }) => track), casts, spells: { '4200': { name: 'Shattering Bolt' } } }, null);
      const cast = units.map((unit) => ({ ...unit, stage: casting.byActor.get(unit.stage.unit.actor)! }));
      let plates: DrawnPlates | null = null;
      const calls = drawn((ctx) => (plates = drawStage(ctx, { ...frameOf(casting), placed: cast, layers: shown, image: () => image, drawPlates: nameplates() })));
      const images = calls.flatMap(({ name, args }) => (name === 'drawImage' ? [args.slice(5) as number[]] : []));
      const nameX = calls.find(({ name, args }) => name === 'fillText' && args[0] === 'Talwyn')!.args[1];
      const texts = calls.flatMap(({ name, args }) => (name === 'fillText' ? [args[0]] : []));
      return { images, nameX, texts, hit: plates!.hit };
    };
    const figure = placed.filter(({ stage }) => stage.unit.actor === left);

    it('have their spec left of the health bar, whose place does not depend on the image', () => {
      const { images, nameX } = plated(figure);

      expect(images).toEqual([[290 - 38 - 3 - 22, 214, 22, 22]]);
      expect(plated(figure, { image: null }).nameX).toBe(nameX);
    });

    it('are picked by their spec', () => {
      expect(plated(figure).hit({ x: 235, y: 225 })).toBe(left);
      expect(plated(figure).hit({ x: 225, y: 225 })).toBeNull();
    });

    it('shown as an icon do not have it twice', () => {
      expect(plated(figure.map((unit) => ({ ...unit, body: null, foot: null }))).images).toHaveLength(1);
    });

    describe('while they cast', () => {
      const bolt: ReplayCast = { caster: left, spellId: 4200, target: null, startMs: 0, endMs: 1_000, outcome: 'completed' };
      const specAt = [227, 214, 22, 22];

      it('show it in a slot that is there without a cast too', () => {
        expect(plated(figure).images).toEqual([specAt]);
        const { images } = plated(figure, { casts: [bolt] });
        expect(images).toHaveLength(2);
        expect(images).toEqual(expect.arrayContaining([specAt, [227, 239, 12, 12]]));
      });

      it('are picked by the cast bar, but not by an empty slot', () => {
        expect(plated(figure, { casts: [bolt] }).hit({ x: 240, y: 245 })).toBe(left);
        expect(plated(figure).hit({ x: 240, y: 245 })).toBeNull();
      });

      it('have no slot with casts turned off', () => {
        expect(plated(figure, { casts: [bolt], shown: { ...layers, casts: false } }).images).toEqual([[227, 229, 22, 22]]);
      });

      it('show nothing once they are dead', () => {
        expect(plated(figure.map((unit) => ({ ...unit, dead: true })), { casts: [bolt] }).images).toEqual([specAt]);
      });

      it('show nothing once they have fallen after a kill', () => {
        const fallen = placed.map((unit) => ({ ...unit, body: { ...unit.body, fallen: unit.stage.unit.actor === boss } }));
        const { texts } = plated(fallen, { casts: [bolt, { ...bolt, caster: boss }] });
        expect([texts.includes('Shattering B…'), texts.includes('Shattering Bolt')]).toEqual([true, false]);
      });

      it("cut a spell's name to the width of each plate", () => {
        const { texts } = plated(placed, { casts: [bolt, { ...bolt, caster: boss }] });
        expect(texts).toEqual(expect.arrayContaining(['Shattering Bolt', 'Shattering B…']));
      });

      it('show the number of a spell without a known name', () => {
        expect(plated(figure, { casts: [{ ...bolt, spellId: 4300 }] }).texts).toContain('Spell 4300');
      });

      it('show the time left of a boss only', () => {
        const timed = (caster: number) => plated(placed, { casts: [{ ...bolt, caster }] }).texts.includes(formatSeconds(500));
        expect([timed(left), timed(boss)]).toEqual([false, true]);
      });
    });
  });
});
