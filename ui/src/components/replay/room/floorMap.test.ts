import { describe, expect, it } from 'vitest';
import { floorMap } from './floorMap';
import type { RoomMesh } from './roomFile';

const SIZE = 100;
const steps = (yards: number) => Math.round(((yards + SIZE / 2) / SIZE) * 65535);

/** A level square of 20 × 20 yd around the centre, facing up unless `down`. */
function square(height: number, { down = false, ...mesh }: Partial<RoomMesh> & { down?: boolean } = {}): RoomMesh {
  const corners = [[-10, -10], [10, -10], [10, 10], [-10, 10]];
  return {
    positions: new Uint16Array(corners.flatMap(([x, y]) => [steps(x), steps(y), steps(height), 0])),
    origin: [-SIZE / 2, -SIZE / 2, -SIZE / 2],
    size: SIZE,
    normals: new Int8Array(16),
    uvs: [],
    colors: new Uint8Array(16),
    weights: null,
    weightMap: null,
    indices: new Uint16Array(down ? [0, 2, 1, 0, 3, 2] : [0, 1, 2, 0, 2, 3]),
    textures: [null],
    mix: 'single',
    look: 'solid',
    twoSided: false,
    strength: 1,
    instances: null,
    ...mesh,
  };
}

const heightInTheMiddle = (...meshes: RoomMesh[]) => floorMap(meshes, 30).heightAt(1, 1);

describe('floorMap', () => {
  it("takes the floor nearest to the room's height, in any order", () => {
    expect(heightInTheMiddle(square(2), square(40))).toBeCloseTo(2, 2);
    expect(heightInTheMiddle(square(40), square(2))).toBeCloseTo(2, 2);
  });

  it('stands units on what covers the floor closely, but in shallow water', () => {
    expect(heightInTheMiddle(square(0), square(0.4))).toBeCloseTo(0.4, 2);
    expect(heightInTheMiddle(square(0.4), square(0))).toBeCloseTo(0.4, 2);
    expect(heightInTheMiddle(square(0), square(0.4, { look: 'liquid' }))).toBeCloseTo(0, 2);
  });

  it('stands nobody on a surface that faces down, unless it is a liquid', () => {
    expect(heightInTheMiddle(square(2, { down: true }))).toBeNull();
    expect(heightInTheMiddle(square(2, { down: true, look: 'liquid' }))).toBeCloseTo(2, 2);
  });

  it('stands nobody on a glow', () => {
    expect(heightInTheMiddle(square(2, { look: 'glow' }))).toBeNull();
  });

  it('rises evenly along a slope and drops at once at a ledge', () => {
    const corners = [[-10, -10, 0], [10, -10, 10], [10, 10, 10], [-10, 10, 0]];
    const slope = floorMap([square(0, { positions: new Uint16Array(corners.flatMap(([x, y, z]) => [steps(x), steps(y), steps(z), 0])) })], 30);
    for (const x of [1, 1.1, 1.2, 1.3, 1.4, 1.5]) expect(slope.heightAt(x, 1)).toBeCloseTo(5 + x / 2, 2);

    const below = square(-20, { positions: new Uint16Array([[10, -10], [30, -10], [30, 10], [10, 10]].flatMap(([x, y]) => [steps(x), steps(y), steps(-20), 0])) });
    const ledge = floorMap([square(0), below], 30);
    for (const x of [9.6, 9.9, 10.1, 10.4]) expect([0, -20]).toContain(Math.round(ledge.heightAt(x, 1)! * 10) / 10 + 0);
  });

  it('has no height beside the floor or outside the room', () => {
    const floor = floorMap([square(2)], 30);
    expect(floor.heightAt(20, 0)).toBeNull();
    expect(floor.heightAt(500, 0)).toBeNull();
  });
});
