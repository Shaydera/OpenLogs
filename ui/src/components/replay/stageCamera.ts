import { type Bounds, type Camera, fitCamera, panCamera, pinchCamera, zoomAt } from './camera';
import { STAGE_PAD_PX, type StageUnit } from './stageDraw';
import { type StageView, flatView } from './stageView';

export type Point = { x: number; y: number };
export type DragButton = 'main' | 'secondary';

/** How the viewer moves around a stage. Points are in px from the stage's top left. */
export interface StageCamera {
  /** What dragging with each button does. */
  readonly drags: Record<DragButton, 'moves' | 'turns' | null>;
  /** Fits again, unless the user has moved the view. */
  resize(w: number, h: number): void;
  /** Back to the opening view. */
  fit(): void;
  /** Looks at a unit that is at `at` at the moment `now`. */
  centre(stage: StageUnit, at: { x: number; y: number }, now: number): void;
  /** Starts a drag at `from`; the returned function moves the view to where the pointer is now. */
  drag(from: Point, button: DragButton): (to: Point) => void;
  /** Starts a two-finger gesture at `from`, like `drag`. */
  pinch(from: [Point, Point]): (to: [Point, Point]) => void;
  /** Zooms by `factor` (above 1 zooms in) towards `at`; `false` at the zoom limit. */
  zoom(factor: number, at: Point): boolean;
  /** Turns the view by steps to the right and up; `false` when it cannot turn. */
  turn(right: number, up: number): boolean;
  view(now: number, options?: ViewOptions): StageView;
}

export interface ViewOptions {
  /** Whether a kill has ended by now, so that bosses may have fallen since. */
  killIsOver: boolean;
  /** Whether the nameplates have room for casts. */
  casts: boolean;
}

const EMPTY_CAMERA: Camera = { cx: 0, cy: 0, scale: 4 };

/** The camera over the flat map, which opens on `frame`. */
export function flatCamera(frame: Bounds | null): StageCamera & { readonly flat: Camera } {
  let w = 0;
  let h = 0;
  let cam: Camera | null = null;
  let userMoved = false;

  const current = (): Camera => (cam ??= frame ? fitCamera(frame, w, h, STAGE_PAD_PX) : EMPTY_CAMERA);
  const move = (next: Camera) => {
    cam = next;
    userMoved = true;
  };

  return {
    drags: { main: 'moves', secondary: null },
    get flat() {
      return current();
    },
    resize(width, height) {
      w = width;
      h = height;
      if (!userMoved) cam = null;
    },
    fit() {
      cam = null;
      userMoved = false;
    },
    centre(_, at) {
      cam = { ...current(), cx: at.x, cy: at.y };
    },
    drag(from) {
      const origin = current();
      return (to) => move(panCamera(origin, to.x - from.x, to.y - from.y));
    },
    pinch(from) {
      const origin = current();
      return (to) => move(pinchCamera(origin, from, to, w, h));
    },
    zoom(factor, at) {
      const before = current();
      const next = zoomAt(before, factor, at.x, at.y, w, h);
      if (next.scale === before.scale) return false;
      move(next);
      return true;
    },
    turn: () => false,
    view: () => flatView(current(), w, h),
  };
}
