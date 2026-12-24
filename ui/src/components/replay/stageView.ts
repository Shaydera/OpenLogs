import { type Camera, facingOnScreen, toScreen } from './camera';
import type { StageUnit } from './stageDraw';

export type ScreenPoint = [x: number, y: number];

/** `footX`/`footY`: the spot on the floor below the icon, which on the flat map is the icon's own. `depth` grows away from the viewer. */
export interface StageSpot {
  x: number;
  y: number;
  footX: number;
  footY: number;
  depth: number;
}

export type ScreenBox = { left: number; right: number; top: number; bottom: number };

/** A circle on the floor as it lies on screen. */
export interface StageCircle extends ScreenBox {
  /** Adds the outline to the current path. */
  trace(ctx: CanvasRenderingContext2D): void;
}

/** Where the world lands on a stage of `w` × `h` px. Whatever lies behind the viewer is `null`. */
export interface StageView {
  w: number;
  h: number;
  unit(stage: StageUnit, at: { x: number; y: number }): StageSpot | null;
  spot(x: number, y: number): StageSpot | null;
  circle(x: number, y: number, radiusYd: number): StageCircle | null;
  /** The screen direction (length 1) of a logged facing at a world point. */
  facing(x: number, y: number, facing: number): ScreenPoint;
}

/** The map from above. */
export function flatView(cam: Camera, w: number, h: number): StageView {
  const spot = (worldX: number, worldY: number): StageSpot => {
    const [x, y] = toScreen(cam, worldX, worldY, w, h);
    return { x, y, footX: x, footY: y, depth: 0 };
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
    facing: (_x, _y, facing) => facingOnScreen(facing),
  };
}
