import { type Camera, facingOnScreen, toScreen } from './camera';
import type { StageUnit } from './stageDraw';

export type ScreenPoint = [x: number, y: number];

export interface StageSpot {
  x: number;
  y: number;
  /** Grows away from the viewer. */
  depth: number;
  /** Where a unit whose icon floats above it stands; `null` on the flat map. */
  foot: { x: number; y: number; ring: StageCircle | null } | null;
  /** What a unit shown as a model covers: `halfWidth` px on both sides of the line through its body, with a ring of `ringYd` around its feet and an `arrow` in front of that to where it looks. `fallen` once it is dead or fell after a kill. */
  body: { from: { x: number; y: number }; to: { x: number; y: number }; halfWidth: number; ringYd: number; pxPerYard: number; arrow: ScreenPoint[] | null; fallen: boolean } | null;
}

export type ScreenBox = { left: number; right: number; top: number; bottom: number };

/** A circle on the floor as it lies on screen. */
export interface StageCircle extends ScreenBox {
  /** Adds the outline to the current path. */
  trace(ctx: CanvasRenderingContext2D): void;
}

/** A circle seen at an angle, by its outline. */
export function circleThrough(outline: ScreenPoint[]): StageCircle {
  const xs = outline.map(([x]) => x);
  const ys = outline.map(([, y]) => y);
  return {
    left: Math.min(...xs),
    right: Math.max(...xs),
    top: Math.min(...ys),
    bottom: Math.max(...ys),
    trace: (ctx) => tracePolygon(ctx, outline),
  };
}

export function tracePolygon(ctx: CanvasRenderingContext2D, corners: ScreenPoint[]) {
  corners.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
  ctx.closePath();
}

/** Where the world lands on a stage of `w` × `h` px. Whatever lies behind the viewer is `null`. */
export interface StageView {
  w: number;
  h: number;
  unit(stage: StageUnit, at: { x: number; y: number; facing: number; dead: boolean }): StageSpot | null;
  spot(x: number, y: number): StageSpot | null;
  /** `around` is the unit the circle goes along with, if any. */
  circle(x: number, y: number, radiusYd: number, around?: StageUnit): StageCircle | null;
  /** The screen direction (length 1) a unit at a world point faces. */
  facing(stage: StageUnit, at: { x: number; y: number; facing: number }): ScreenPoint;
}

/** The map from above. */
export function flatView(cam: Camera, w: number, h: number): StageView {
  const spot = (worldX: number, worldY: number): StageSpot => {
    const [x, y] = toScreen(cam, worldX, worldY, w, h);
    return { x, y, depth: 0, foot: null, body: null };
  };
  return {
    w,
    h,
    unit: (_, at) => spot(at.x, at.y),
    spot,
    circle(worldX, worldY, radiusYd) {
      const { x, y } = spot(worldX, worldY);
      const r = radiusYd * cam.scale;
      return { left: x - r, right: x + r, top: y - r, bottom: y + r, trace: (ctx) => ctx.arc(x, y, r, 0, 2 * Math.PI) };
    },
    facing: (_, { facing }) => facingOnScreen(facing),
  };
}
