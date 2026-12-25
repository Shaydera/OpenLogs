import { useApp } from '../../store';
import { pressGesture, wheelZoomFactor } from '../views/zoomGeometry';
import { pinchMoves } from './camera';
import type { DragButton, Point, StageCamera } from './stageCamera';

const LINE_PX = 16;
const PAGE_PX = 800;
/** Wheel events this close together are one turn: notches past a zoom limit must not scroll the page. */
const WHEEL_TURN_MS = 250;
const KEY_ZOOM = 1.25;
const SECONDARY_BUTTON = 2;
const ARROW_TURNS: Record<string, [right: number, up: number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };

interface GestureEvents {
  /** The view moved or a gesture began or ended. */
  change(): void;
  click(at: Point): void;
  hover(at: Point | null): void;
}

/** Lets pointer, wheel and keys on `element` move the camera `camera` returns at that moment. */
export function wireGestures(element: HTMLElement, camera: () => StageCamera, on: GestureEvents): { dragging(): boolean; dispose(): void } {
  const touches = new Map<number, Point>();
  let press: { pointerId: number; start: Point; button: DragButton; moveTo: (to: Point) => void; dragging: boolean } | null = null;
  let pinch: { ids: [number, number]; from: [Point, Point]; moveTo: (to: [Point, Point]) => void } | null = null;
  let wheelTurnUntil = -Infinity;

  const local = (event: MouseEvent): Point => {
    const box = element.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };

  /** Following would pull the camera straight back to the selected unit. */
  const stopFollowing = () => {
    if (useApp.getState().replay.follow) useApp.getState().setReplayFollow(false);
  };

  const down = (event: PointerEvent) => {
    const button = event.button === SECONDARY_BUTTON && camera().drags.secondary ? 'secondary' : 'main';
    if (event.pointerType === 'mouse' && event.button !== 0 && button === 'main') return;
    const at = local(event);
    if (event.pointerType === 'touch') {
      if (event.isPrimary) {
        touches.clear();
        pinch = null;
      }
      touches.set(event.pointerId, at);
      if (touches.size === 2) {
        const ids = [...touches.keys()] as [number, number];
        const from: [Point, Point] = [touches.get(ids[0]) ?? at, touches.get(ids[1]) ?? at];
        pinch = { ids, from, moveTo: camera().pinch(from) };
        press = null;
      }
      if (touches.size > 1) return;
    }
    press = { pointerId: event.pointerId, start: at, button, moveTo: camera().drag(at, button), dragging: false };
    element.setPointerCapture?.(event.pointerId);
  };

  const move = (event: PointerEvent) => {
    const at = local(event);
    if (touches.has(event.pointerId)) touches.set(event.pointerId, at);
    if (pinch) {
      if (!pinch.ids.includes(event.pointerId)) return;
      const [a, b] = pinch.ids.map((id) => touches.get(id) ?? at);
      if (pinchMoves(pinch.from, [a, b])) stopFollowing();
      pinch.moveTo([a, b]);
      on.change();
      return;
    }
    if (press && event.pointerId === press.pointerId) {
      if (!press.dragging) {
        if (pressGesture(at.x - press.start.x, at.y - press.start.y, false) === 'click') return;
        press.dragging = true;
        if (camera().drags[press.button] === 'moves') stopFollowing();
      }
      press.moveTo(at);
      on.change();
      return;
    }
    if (event.pointerType === 'mouse') on.hover(at);
  };

  const finish = (event: PointerEvent, completed: boolean) => {
    touches.delete(event.pointerId);
    if (pinch?.ids.includes(event.pointerId)) pinch = null;
    if (!press || event.pointerId !== press.pointerId) return;
    if (completed && press.button === 'main' && !press.dragging) on.click(local(event));
    press = null;
    on.change();
  };
  const up = (event: PointerEvent) => finish(event, true);
  const cancel = (event: PointerEvent) => finish(event, false);
  const leave = () => on.hover(null);

  const wheel = (event: WheelEvent) => {
    if (event.deltaY === 0) return;
    const unit = event.deltaMode === 1 ? LINE_PX : event.deltaMode === 2 ? PAGE_PX : 1;
    const zoomed = camera().zoom(1 / wheelZoomFactor(event.deltaY * unit), local(event));
    const turning = event.timeStamp < wheelTurnUntil;
    // A fresh turn that cannot zoom any further leaves a plain wheel to the page; Ctrl + wheel stays here so it cannot resize the UI.
    if (!turning && !zoomed && !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    wheelTurnUntil = event.timeStamp + WHEEL_TURN_MS;
    on.change();
  };

  const refit = (event: Event) => {
    event.preventDefault();
    camera().fit();
    on.change();
  };

  const key = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === '0') {
      refit(event);
      return;
    }
    if (event.shiftKey && event.key in ARROW_TURNS) {
      if (!camera().turn(...ARROW_TURNS[event.key])) return;
      event.preventDefault();
      // Arrow keys jump in time further up.
      event.stopPropagation();
      on.change();
      return;
    }
    const factor = event.key === '+' || event.key === '=' ? KEY_ZOOM : event.key === '-' ? 1 / KEY_ZOOM : null;
    if (factor === null) return;
    event.preventDefault();
    camera().zoom(factor, { x: element.clientWidth / 2, y: element.clientHeight / 2 });
    on.change();
  };

  const menu = (event: Event) => {
    if (camera().drags.secondary) event.preventDefault();
  };

  const controller = new AbortController();
  const { signal } = controller;
  element.addEventListener('pointerdown', down, { signal });
  element.addEventListener('pointermove', move, { signal });
  element.addEventListener('pointerup', up, { signal });
  element.addEventListener('pointercancel', cancel, { signal });
  element.addEventListener('lostpointercapture', cancel, { signal });
  element.addEventListener('pointerleave', leave, { signal });
  element.addEventListener('wheel', wheel, { signal, passive: false });
  element.addEventListener('dblclick', refit, { signal });
  element.addEventListener('keydown', key, { signal });
  element.addEventListener('contextmenu', menu, { signal });

  return {
    dragging: () => pinch !== null || (press?.dragging ?? false),
    dispose: () => controller.abort(),
  };
}
