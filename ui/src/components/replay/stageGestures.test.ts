import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState, useApp } from '../../store';
import { type StageCamera, flatCamera } from './stageCamera';
import { wireGestures } from './stageGestures';

vi.mock('../../api/client', () => ({ api: {} }));

const RIGHT_BUTTON = 2;
const element = document.body.appendChild(document.createElement('div'));
const click = vi.fn();
const following = () => useApp.getState().replay.follow;
const pointer = (type: string, x: number, y: number, init: PointerEventInit) => element.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y, isPrimary: true, ...init }));
const map = flatCamera({ minX: 0, maxX: 100, minY: 0, maxY: 100 });
const room: StageCamera = { ...map, drags: { main: 'turns', secondary: 'moves' } };

let gestures: ReturnType<typeof wireGestures>;
const wire = (camera: StageCamera) => {
  gestures = wireGestures(element, () => camera, { change() {}, click, hover() {} });
};

beforeEach(() => {
  useApp.setState({ ...initialState(), replay: { ...initialState().replay, selected: 1, follow: true } });
  click.mockReset();
  map.resize(640, 480);
});
afterEach(() => gestures.dispose());

describe('a pen with its button held', () => {
  const pen = { pointerId: 1, pointerType: 'pen', button: RIGHT_BUTTON };
  const drag = () => {
    pointer('pointerdown', 100, 100, pen);
    pointer('pointermove', 160, 100, pen);
    pointer('pointerup', 160, 100, pen);
  };

  it('clicks and moves on the map like without', () => {
    wire(map);
    pointer('pointerdown', 100, 100, pen);
    pointer('pointerup', 100, 100, pen);
    expect(click).toHaveBeenCalledWith({ x: 100, y: 100 });

    drag();
    expect(following()).toBe(false);
  });

  it('moves the room, which a plain drag only turns', () => {
    wire(room);
    pointer('pointerdown', 100, 100, { ...pen, button: 0 });
    pointer('pointermove', 160, 100, pen);
    pointer('pointerup', 160, 100, pen);
    expect(following()).toBe(true);

    drag();
    expect(following()).toBe(false);
  });
});

describe('two fingers in a room', () => {
  const finger = (pointerId: number): PointerEventInit => ({ pointerId, pointerType: 'touch', isPrimary: pointerId === 1 });
  const twoFingers = (to: [first: number, second: number]) => {
    wire(room);
    pointer('pointerdown', 200, 200, finger(1));
    pointer('pointerdown', 300, 200, finger(2));
    pointer('pointermove', 200, 205, finger(1));
    expect(following(), 'a trembling finger').toBe(true);
    pointer('pointermove', to[0], 200, finger(1));
    pointer('pointermove', to[1], 200, finger(2));
  };

  it('move the view away from a followed unit', () => {
    twoFingers([260, 360]);
    expect(following()).toBe(false);
  });

  it('keep following while they only zoom', () => {
    twoFingers([150, 370]);
    expect(following()).toBe(true);
  });
});
