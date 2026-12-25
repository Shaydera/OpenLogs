import type { BoneTrack, FigureModel } from './figureFile';
import type { ClipPoint, Pose } from './motion';
import type { RoomPoint } from './orbit';

/** Numbers per bone in `bonePlaces`: the rows of a 3 × 4 matrix. */
export const BONE_NUMBERS = 12;
const TURN_STEPS = 32767;

/** Three numbers of the move, four of the turn and three of the scale. */
const LOCAL_NUMBERS = 10;
const LOCAL_START = { move: 0, turn: 3, scale: 7 };
const AT_REST = [0, 0, 0, 0, 0, 0, 1, 1, 1, 1];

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
  const locals = localsAt(model, now);
  if (before) mix(localsAt(model, before), locals, share);
  for (const { lengthMs, tracks } of loops) applyTracks(tracks, loopMs % lengthMs, locals);

  const root = rootOf(place);
  const rows = new Float32Array(skeleton.length * BONE_NUMBERS);
  skeleton.forEach(({ parent, pivot }, bone) => {
    const own = matrixAround(pivot, locals.subarray(bone * LOCAL_NUMBERS));
    rows.set(product(parent === null ? root : rows.subarray(parent * BONE_NUMBERS), own), bone * BONE_NUMBERS);
  });
  return rows;
}

/** How tall the standing model is, and how far it reaches to its narrower sides; yards at scale 1. */
export function sizeOf(model: FigureModel): { height: number; halfWidth: number } {
  const standing: Pose = { now: { movement: 'stand', atMs: 0 }, before: null, share: 1 };
  const rows = bonePlaces(model, standing, 0, { at: [0, 0, 0], facing: 0, scale: 1 });
  const reach = [0, 0, 0];
  for (const { mesh, bones, shares } of model.parts) {
    for (let corner = 0; corner < bones.length; corner += 4) {
      const resting = mesh.origin.map((start, axis) => start + (mesh.positions[corner + axis] / 65535) * mesh.size);
      for (let axis = 0; axis < 3; axis++) {
        let value = 0;
        for (let i = corner; i < corner + 4; i++) {
          const row = bones[i] * BONE_NUMBERS + axis * 4;
          value += (shares[i] / 255) * (rows[row] * resting[0] + rows[row + 1] * resting[1] + rows[row + 2] * resting[2] + rows[row + 3]);
        }
        reach[axis] = Math.max(reach[axis], axis === 2 ? value : Math.abs(value));
      }
    }
  }
  return { height: reach[2], halfWidth: Math.min(reach[0], reach[1]) };
}

function localsAt({ skeleton, clips }: FigureModel, { movement, atMs }: ClipPoint): Float32Array {
  const locals = new Float32Array(skeleton.length * LOCAL_NUMBERS);
  for (let bone = 0; bone < skeleton.length; bone++) locals.set(AT_REST, bone * LOCAL_NUMBERS);
  applyTracks(clips.find((clip) => clip.movement === movement)?.tracks ?? [], atMs, locals);
  return locals;
}

function applyTracks(tracks: BoneTrack[], atMs: number, locals: Float32Array) {
  for (const { bone, kind, times, values } of tracks) {
    let next = 0;
    while (next < times.length && times[next] <= atMs) next++;
    const [from, to] = [Math.max(next - 1, 0), Math.min(next, times.length - 1)];
    const share = to > from ? (atMs - times[from]) / (times[to] - times[from]) : 0;
    const width = kind === 'turn' ? 4 : 3;
    const step = kind === 'turn' ? TURN_STEPS : 1;
    const start = bone * LOCAL_NUMBERS + LOCAL_START[kind];
    for (let i = 0; i < width; i++) locals[start + i] = values[to * width + i] / step;
    const earlier = Array.from({ length: width }, (_, i) => values[from * width + i] / step);
    blend(earlier, locals.subarray(start, start + width), share);
  }
}

/** Moves `to` back towards `from`, of which `1 - share` stays. */
function mix(from: Float32Array, to: Float32Array, share: number) {
  for (let bone = 0; bone < from.length; bone += LOCAL_NUMBERS) {
    for (const [start, width] of [[LOCAL_START.move, 3], [LOCAL_START.turn, 4], [LOCAL_START.scale, 3]]) {
      blend(from.subarray(bone + start, bone + start + width), to.subarray(bone + start, bone + start + width), share);
    }
  }
}

function blend(from: ArrayLike<number>, to: Float32Array, share: number) {
  const isTurn = to.length === 4;
  // A turn and its negative are the same; the nearer one keeps the bone from going the long way round.
  const sign = isTurn && from[0] * to[0] + from[1] * to[1] + from[2] * to[2] + from[3] * to[3] < 0 ? -1 : 1;
  for (let i = 0; i < to.length; i++) to[i] = sign * from[i] * (1 - share) + to[i] * share;
  if (!isTurn) return;
  const length = Math.hypot(to[0], to[1], to[2], to[3]) || 1;
  for (let i = 0; i < 4; i++) to[i] /= length;
}

function matrixAround(pivot: RoomPoint, local: Float32Array): number[] {
  const [mx, my, mz, x, y, z, w, ...scale] = local;
  const turn = [
    [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
    [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
    [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
  ];
  const moved = [mx, my, mz];
  return turn.flatMap((row, axis) => {
    const [a, b, c] = row.map((value, column) => value * scale[column]);
    return [a, b, c, pivot[axis] + moved[axis] - a * pivot[0] - b * pivot[1] - c * pivot[2]];
  });
}

function rootOf({ at, facing, scale }: FigurePlace): number[] {
  const [north, west] = [Math.cos(facing) * scale, Math.sin(facing) * scale];
  return [north, -west, 0, at[0], west, north, 0, at[1], 0, 0, scale, at[2]];
}

function product(a: ArrayLike<number>, b: ArrayLike<number>): number[] {
  const rows: number[] = [];
  for (let row = 0; row < 12; row += 4) {
    for (let column = 0; column < 4; column++) {
      rows.push(a[row] * b[column] + a[row + 1] * b[column + 4] + a[row + 2] * b[column + 8] + (column === 3 ? a[row + 3] : 0));
    }
  }
  return rows;
}
