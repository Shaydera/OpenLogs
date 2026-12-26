import { describe, expect, it } from 'vitest';
import { figureFixture } from '../../../test/figureFixture';
import { bonePlaces, lyingIn, sizeOf } from './figurePose';
import type { ClipPoint, Pose } from './motion';

const only = (movement: ClipPoint['movement'], atMs = 0): Pose => ({ now: { movement, atMs }, before: null, share: 1 });
const root = { at: [0, 0, 0] as [number, number, number], facing: 0, scale: 1 };

/** Where `bone` carries a point of the resting model. */
function carried(rows: Float32Array, bone: number, [x, y, z]: number[]): number[] {
  return [0, 1, 2].map((row) => {
    const at = bone * 12 + row * 4;
    return rows[at] * x + rows[at + 1] * y + rows[at + 2] * z + rows[at + 3];
  });
}
const near = (point: number[]) => point.map((value) => expect.closeTo(value, 2));

describe('the bones of a figure', () => {
  it('leave the model as it is while nothing moves them', () => {
    expect(carried(bonePlaces(figureFixture, only('stand'), 0, root), 1, [0, 0, 4])).toEqual(near([0, 0, 4]));
  });

  it('turn around their own place, and halfway between two moments by half', () => {
    expect(carried(bonePlaces(figureFixture, only('walk', 1000), 0, root), 1, [0, 0, 4])).toEqual(near([0, 2, 2]));
    expect(carried(bonePlaces(figureFixture, only('walk', 500), 0, root), 1, [0, 0, 4])).toEqual(near([0, 1.41, 3.41]));
  });

  it('go along with what they hang on', () => {
    expect(carried(bonePlaces(figureFixture, only('death'), 0, root), 1, [0, 0, 4])).toEqual(near([0, 0, 3]));
  });

  it('pass from one movement to the next', () => {
    const halfway: Pose = { now: { movement: 'death', atMs: 0 }, before: { movement: 'stand', atMs: 0 }, share: 0.5 };
    expect(carried(bonePlaces(figureFixture, halfway, 0, root), 1, [0, 0, 4])).toEqual(near([0, 0, 3.5]));
  });

  it('keep up what goes on beside every movement', () => {
    expect(carried(bonePlaces(figureFixture, only('stand'), 250, root), 0, [1, 0, 0])).toEqual(near([1.5, 0, 0]));
  });

  it('stand where the unit does, turned and as big as it is', () => {
    const west = { at: [10, 20, 5] as [number, number, number], facing: Math.PI / 2, scale: 3 };
    expect(carried(bonePlaces(figureFixture, only('stand'), 0, west), 0, [1, 0, 1])).toEqual(near([10, 23, 8]));
  });
});

it('the size of a figure is that of its standing model', () => {
  expect(sizeOf(figureFixture).height).toBeCloseTo(4, 2);
});

it('says where a model lies once it has fallen', () => {
  const onItsBack = new Int16Array([0, -23170, 0, 23170]);
  const death = { movement: 'death' as const, lengthMs: 1000, yardsPerSecond: 0, tracks: [{ bone: 0, kind: 'turn' as const, times: new Uint16Array([0]), values: onItsBack }] };
  const { from, to } = lyingIn({ ...figureFixture, clips: [death], loops: [] })!;

  expect([from[0], to[0]].map(Math.round)).toEqual([-4, 0]);
  expect(lyingIn({ ...figureFixture, clips: [] })).toBeNull();
});
