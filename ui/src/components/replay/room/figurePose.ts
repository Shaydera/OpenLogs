import { lastAtOrBefore } from '../playback';
import type { BoneTrack, FigureModel } from './figureFile';
import type { ClipPoint, Pose } from './motion';
import type { RoomPoint } from './orbit';

/** Numbers per bone in `bonePlaces`: the rows of a 3 × 4 matrix. */
export const BONE_NUMBERS = 12;
/** Corners name their bones by a byte. */
const MAX_BONES = 256;

/** Three numbers of the move, four of the turn and three of the scale. */
const LOCAL_NUMBERS = 10;
const LOCAL_START = { move: 0, turn: 3, scale: 7 };
const AT_REST = [0, 0, 0, 0, 0, 0, 1, 1, 1, 1];

// Dozens of figures are posed for every picture, so nothing here makes arrays to throw away.
const locals = new Float32Array(MAX_BONES * LOCAL_NUMBERS);
const earlierLocals = new Float32Array(MAX_BONES * LOCAL_NUMBERS);

export interface FigurePlace {
  at: RoomPoint;
  /** Radians, 0 north and growing to the west. */
  facing: number;
  /** Yards per yard of the model. */
  scale: number;
}

/** What each bone does to the resting model's points to put them where the figure is. `loopMs` is the time of what goes on beside every movement. */
export function bonePlaces(model: FigureModel, { now, before, share }: Pose, loopMs: number, place: FigurePlace): Float32Array<ArrayBuffer> {
  const { skeleton, loops } = model;
  poseLocals(model, now, locals);
  if (before) {
    poseLocals(model, before, earlierLocals);
    for (let bone = 0; bone < skeleton.length * LOCAL_NUMBERS; bone += LOCAL_NUMBERS) {
      blend(earlierLocals, bone + LOCAL_START.move, locals, bone + LOCAL_START.move, share, locals, bone + LOCAL_START.move);
      blendTurn(earlierLocals, bone + LOCAL_START.turn, locals, bone + LOCAL_START.turn, share, locals, bone + LOCAL_START.turn);
      blend(earlierLocals, bone + LOCAL_START.scale, locals, bone + LOCAL_START.scale, share, locals, bone + LOCAL_START.scale);
    }
  }
  for (const { lengthMs, tracks } of loops) applyTracks(tracks, loopMs % lengthMs, locals);

  const root = rootOf(place);
  const rows = new Float32Array(skeleton.length * BONE_NUMBERS);
  for (let bone = 0; bone < skeleton.length; bone++) {
    const { parent, pivot } = skeleton[bone];
    if (parent === null) placeBone(root, 0, pivot, bone, rows);
    else placeBone(rows, parent * BONE_NUMBERS, pivot, bone, rows);
  }
  return rows;
}

/** How tall the standing model is, and how far it reaches to its narrower sides; yards at scale 1. */
export function sizeOf(model: FigureModel): { height: number; halfWidth: number } {
  const [x, y, z] = reachOf(model, { movement: 'stand', atMs: 0 });
  return { height: Math.max(0, z.max), halfWidth: Math.min(Math.max(-x.min, x.max), Math.max(-y.min, y.max)) };
}

/** The line along the middle of a fallen model and how far it reaches to both sides of it; x where it looked, y to its left, yards at scale 1. */
export interface Lying {
  from: [x: number, y: number];
  to: [x: number, y: number];
  halfWidth: number;
}

/** `null` for a model that cannot fall. */
export function lyingIn(model: FigureModel): Lying | null {
  const fall = model.clips.find(({ movement }) => movement === 'death');
  if (!fall) return null;
  const [x, y] = reachOf(model, { movement: 'death', atMs: fall.lengthMs });
  const [length, width] = [x.max - x.min, y.max - y.min];
  const middle = { x: (x.min + x.max) / 2, y: (y.min + y.max) / 2 };
  return length >= width
    ? { from: [x.min, middle.y], to: [x.max, middle.y], halfWidth: width / 2 }
    : { from: [middle.x, y.min], to: [middle.x, y.max], halfWidth: length / 2 };
}

/** From where to where the model reaches along each axis at that point of a movement. */
function reachOf(model: FigureModel, now: ClipPoint): { min: number; max: number }[] {
  const rows = bonePlaces(model, { now, before: null, share: 1 }, 0, { at: [0, 0, 0], facing: 0, scale: 1 });
  const reach = [0, 1, 2].map(() => ({ min: Infinity, max: -Infinity }));
  for (const { mesh, bones, shares } of model.parts) {
    for (let corner = 0; corner < bones.length; corner += 4) {
      const resting = mesh.origin.map((start, axis) => start + (mesh.positions[corner + axis] / 65535) * mesh.size);
      for (let axis = 0; axis < 3; axis++) {
        let value = 0;
        for (let i = corner; i < corner + 4; i++) {
          const row = bones[i] * BONE_NUMBERS + axis * 4;
          value += (shares[i] / 255) * (rows[row] * resting[0] + rows[row + 1] * resting[1] + rows[row + 2] * resting[2] + rows[row + 3]);
        }
        reach[axis].min = Math.min(reach[axis].min, value);
        reach[axis].max = Math.max(reach[axis].max, value);
      }
    }
  }
  return reach;
}

function poseLocals({ skeleton, clips }: FigureModel, { movement, atMs }: ClipPoint, into: Float32Array) {
  for (let bone = 0; bone < skeleton.length; bone++) into.set(AT_REST, bone * LOCAL_NUMBERS);
  const clip = clips.find((known) => known.movement === movement);
  if (clip) applyTracks(clip.tracks, atMs, into);
}

function applyTracks(tracks: BoneTrack[], atMs: number, into: Float32Array) {
  for (const { bone, kind, times, values } of tracks) {
    const last = lastAtOrBefore(times, atMs);
    const [from, to] = [Math.max(last, 0), Math.min(last + 1, times.length - 1)];
    const share = to > from ? (atMs - times[from]) / (times[to] - times[from]) : 1;
    const start = bone * LOCAL_NUMBERS + LOCAL_START[kind];
    if (kind === 'turn') blendTurn(values, from * 4, values, to * 4, share, into, start);
    else blend(values, from * 3, values, to * 3, share, into, start);
  }
}

/** Writes three numbers: `share` of those of `to`, the rest of `from`. */
function blend(from: ArrayLike<number>, fromAt: number, to: ArrayLike<number>, toAt: number, share: number, into: Float32Array, at: number) {
  for (let i = 0; i < 3; i++) into[at + i] = from[fromAt + i] * (1 - share) + to[toAt + i] * share;
}

/** Like `blend` for a quaternion in any unit, which it writes with length 1. */
function blendTurn(from: ArrayLike<number>, fromAt: number, to: ArrayLike<number>, toAt: number, share: number, into: Float32Array, at: number) {
  const [x0, y0, z0, w0] = [from[fromAt], from[fromAt + 1], from[fromAt + 2], from[fromAt + 3]];
  const [x1, y1, z1, w1] = [to[toAt], to[toAt + 1], to[toAt + 2], to[toAt + 3]];
  // A turn and its negative are the same; the nearer one keeps the bone from going the long way round.
  const rest = x0 * x1 + y0 * y1 + z0 * z1 + w0 * w1 < 0 ? share - 1 : 1 - share;
  const [x, y, z, w] = [x0 * rest + x1 * share, y0 * rest + y1 * share, z0 * rest + z1 * share, w0 * rest + w1 * share];
  const length = Math.sqrt(x * x + y * y + z * z + w * w) || 1;
  into[at] = x / length;
  into[at + 1] = y / length;
  into[at + 2] = z / length;
  into[at + 3] = w / length;
}

/** Writes the matrix of `bone`, which moves by its `locals` around its pivot, on top of its parent's in `parents`. */
function placeBone(parents: ArrayLike<number>, parentAt: number, [px, py, pz]: RoomPoint, bone: number, rows: Float32Array) {
  const local = bone * LOCAL_NUMBERS;
  const [x, y, z, w] = [locals[local + 3], locals[local + 4], locals[local + 5], locals[local + 6]];
  const [sx, sy, sz] = [locals[local + 7], locals[local + 8], locals[local + 9]];
  const [a0, a1, a2] = [(1 - 2 * (y * y + z * z)) * sx, 2 * (x * y - z * w) * sy, 2 * (x * z + y * w) * sz];
  const [b0, b1, b2] = [2 * (x * y + z * w) * sx, (1 - 2 * (x * x + z * z)) * sy, 2 * (y * z - x * w) * sz];
  const [c0, c1, c2] = [2 * (x * z - y * w) * sx, 2 * (y * z + x * w) * sy, (1 - 2 * (x * x + y * y)) * sz];
  const a3 = px + locals[local] - a0 * px - a1 * py - a2 * pz;
  const b3 = py + locals[local + 1] - b0 * px - b1 * py - b2 * pz;
  const c3 = pz + locals[local + 2] - c0 * px - c1 * py - c2 * pz;
  const at = bone * BONE_NUMBERS;
  for (let row = 0; row < BONE_NUMBERS; row += 4) {
    const [u, v, t] = [parents[parentAt + row], parents[parentAt + row + 1], parents[parentAt + row + 2]];
    rows[at + row] = u * a0 + v * b0 + t * c0;
    rows[at + row + 1] = u * a1 + v * b1 + t * c1;
    rows[at + row + 2] = u * a2 + v * b2 + t * c2;
    rows[at + row + 3] = u * a3 + v * b3 + t * c3 + parents[parentAt + row + 3];
  }
}

function rootOf({ at, facing, scale }: FigurePlace): number[] {
  const [north, west] = [Math.cos(facing) * scale, Math.sin(facing) * scale];
  return [north, -west, 0, at[0], west, north, 0, at[1], 0, 0, scale, at[2]];
}
