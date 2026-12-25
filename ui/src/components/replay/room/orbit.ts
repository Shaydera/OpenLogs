import type { RaidRoom } from '../../../api/types';
import type { Bounds } from '../camera';
import type { Point } from '../stageCamera';

export type RoomPoint = [x: number, y: number, z: number];

/** A view of the room from `distance` yards away from `target`, which is in the middle of the screen. */
export interface Orbit {
  /** In yards from the room's centre and floor: x north, y west, z up. */
  target: RoomPoint;
  /** The direction it looks in: 0 north, growing clockwise; radians, as is `tilt`. */
  turn: number;
  /** How far it looks down: 0 along the floor. */
  tilt: number;
  distance: number;
}

/** Top to bottom, in degrees. */
export const FIELD_OF_VIEW = 45;
const OPENING_TILT = 0.72;
const MIN_OPENING_YD = 90;
const MAX_OPENING_YD = 200;
/** Shows the near side of the frame too, which looks larger than the far one. */
const OPENING_MARGIN = 1.25;
/** On a stage narrower than this (width by height) the view opens from further away. */
const OPENING_ASPECT = 1.4;
const MIN_TILT = 0.27;
const MAX_TILT = 1.55;
const MIN_DISTANCE_YD = 14;
const MAX_DISTANCE_YD = 420;
/** Keeps the floor under a pointer at or above the horizon within reach. */
const MIN_DROP = 0.08;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));
const dot = (a: RoomPoint, b: RoomPoint) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

function axesOf({ turn, tilt }: Orbit): { ahead: RoomPoint; right: RoomPoint; up: RoomPoint } {
  const [north, west] = [Math.cos(turn), -Math.sin(turn)];
  const [flat, down] = [Math.cos(tilt), Math.sin(tilt)];
  return { ahead: [north * flat, west * flat, -down], right: [west, -north, 0], up: [north * down, west * down, flat] };
}

export function eyeOf(orbit: Orbit): RoomPoint {
  const { ahead } = axesOf(orbit);
  return orbit.target.map((value, axis) => value - ahead[axis] * orbit.distance) as RoomPoint;
}

const focalPx = (h: number) => h / 2 / Math.tan((FIELD_OF_VIEW * Math.PI) / 360);

/** How large a yard looks that is `depth` yards ahead. */
export const pxPerYard = (depth: number, h: number) => focalPx(h) / depth;

/** Looks north over `frame` (a part of the world), with the fight's floor at `level`, on a stage `aspect` times as wide as high. */
export function openingOrbit(frame: Bounds | null, { centre, radius }: Pick<RaidRoom, 'centre' | 'radius'>, level: number, aspect: number): Orbit {
  const { minX, maxX, minY, maxY } = frame ?? { minX: centre[0] - radius, maxX: centre[0] + radius, minY: centre[1] - radius, maxY: centre[1] + radius };
  const wide = clamp(Math.max(maxX - minX, maxY - minY) * OPENING_MARGIN, MIN_OPENING_YD, MAX_OPENING_YD);
  return {
    target: within(radius, (minX + maxX) / 2 - centre[0], (minY + maxY) / 2 - centre[1], level),
    turn: 0,
    tilt: OPENING_TILT,
    distance: Math.min(MAX_DISTANCE_YD, wide * Math.max(1, OPENING_ASPECT / aspect)),
  };
}

function within(radius: number, x: number, y: number, z: number): RoomPoint {
  const shrink = Math.min(1, radius / Math.max(Math.hypot(x, y), 1e-6));
  return [x * shrink, y * shrink, z];
}

/** Where points of the room land on a screen of `w` × `h` px; `depth` is how far ahead they are, in yards. */
export function projector(orbit: Orbit, w: number, h: number): (at: RoomPoint) => { x: number; y: number; depth: number } {
  const { ahead, right, up } = axesOf(orbit);
  const eye = eyeOf(orbit);
  const focal = focalPx(h);
  return (at) => {
    const from: RoomPoint = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
    const depth = dot(from, ahead);
    return { x: w / 2 + (dot(from, right) * focal) / depth, y: h / 2 - (dot(from, up) * focal) / depth, depth };
  };
}

export const project = (orbit: Orbit, w: number, h: number, at: RoomPoint) => projector(orbit, w, h)(at);

/** The point under a pointer at the height of the view's target. */
export function floorPoint(orbit: Orbit, w: number, h: number, { x, y }: Point): [x: number, y: number] {
  const { ahead, right, up } = axesOf(orbit);
  const [across, above] = [(x - w / 2) / focalPx(h), (h / 2 - y) / focalPx(h)];
  const ray = ahead.map((value, axis) => value + right[axis] * across + up[axis] * above) as RoomPoint;
  const eye = eyeOf(orbit);
  const reach = (eye[2] - orbit.target[2]) / Math.max(-ray[2], MIN_DROP);
  return [eye[0] + ray[0] * reach, eye[1] + ray[1] * reach];
}

/** Turns by radians to the right and up. */
export function turned(orbit: Orbit, right: number, up: number): Orbit {
  return { ...orbit, turn: orbit.turn + right, tilt: clamp(orbit.tilt + up, MIN_TILT, MAX_TILT) };
}

/** Moves the floor under `from` to `to`. */
export function moved(orbit: Orbit, radius: number, w: number, h: number, from: Point, to: Point): Orbit {
  const [a, b] = [floorPoint(orbit, w, h, from), floorPoint(orbit, w, h, to)];
  const [x, y, z] = orbit.target;
  return { ...orbit, target: within(radius, x + a[0] - b[0], y + a[1] - b[1], z) };
}

/** Zooms by `factor` (above 1 zooms in) with the floor under `at` staying there. */
export function zoomed(orbit: Orbit, radius: number, factor: number, w: number, h: number, at: Point): Orbit {
  const distance = clamp(orbit.distance / factor, MIN_DISTANCE_YD, MAX_DISTANCE_YD);
  const share = distance / orbit.distance;
  const [px, py] = floorPoint(orbit, w, h, at);
  const [x, y, z] = orbit.target;
  return { ...orbit, distance, target: within(radius, px + (x - px) * share, py + (y - py) * share, z) };
}
