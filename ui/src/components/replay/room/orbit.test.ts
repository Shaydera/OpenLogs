import { PerspectiveCamera, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';
import { FIELD_OF_VIEW, type Orbit, floorPoint, moved, openingOrbit, project, turned, zoomed } from './orbit';

const W = 1200;
const H = 700;
const RADIUS = 80;
const opening = openingOrbit({ minX: -20, minY: -40, maxX: 40, maxY: 40 }, { centre: [0, 0], radius: RADIUS }, 3, W / H);

/** The same view through the 3D library, whose axes are right, up and backwards. */
function libraryProjects({ target, turn, tilt, distance }: Orbit, [x, y, z]: [number, number, number]) {
  const toLibrary = (north: number, west: number, up: number) => new Vector3(-west, up, -north);
  const camera = new PerspectiveCamera(FIELD_OF_VIEW, W / H, 0.1, 2000);
  const back = Math.cos(tilt) * distance;
  camera.position.copy(toLibrary(target[0] - Math.cos(turn) * back, target[1] + Math.sin(turn) * back, target[2] + Math.sin(tilt) * distance));
  camera.lookAt(toLibrary(...target));
  camera.updateMatrixWorld();
  const at = toLibrary(x, y, z).project(camera);
  return { x: ((at.x + 1) * W) / 2, y: ((1 - at.y) * H) / 2 };
}

describe('orbit', () => {
  it('points land where the 3D library puts them', () => {
    const orbits: Orbit[] = [opening, { target: [12, -30, 5], turn: 2.1, tilt: 0.4, distance: 55 }];
    const points: [number, number, number][] = [[0, 0, 0], [10, 0, 3], [0, 20, 3], [15, -20, 12], [-5, -25, -4], [20, -35, 5]];
    for (const orbit of orbits) {
      for (const point of points) {
        const [ours, theirs] = [project(orbit, W, H, point), libraryProjects(orbit, point)];
        if (ours.depth < 1) continue;
        expect(ours.x).toBeCloseTo(theirs.x, 1);
        expect(ours.y).toBeCloseTo(theirs.y, 1);
      }
    }
  });

  it('north is up and west is left in the opening view', () => {
    const [x, y, z] = opening.target;
    const middle = project(opening, W, H, opening.target);
    expect(project(opening, W, H, [x + 10, y, z]).y).toBeLessThan(middle.y);
    expect(project(opening, W, H, [x, y + 10, z]).x).toBeLessThan(middle.x);
  });

  it('keeps the floor point under the pointer while zooming and moving', () => {
    const from = { x: 400, y: 500 };
    const to = { x: 520, y: 430 };
    const grabbed: [number, number, number] = [...floorPoint(opening, W, H, from), opening.target[2]];

    const near = project(zoomed(opening, RADIUS, 1.5, W, H, from), W, H, grabbed);
    expect(Math.hypot(near.x - from.x, near.y - from.y)).toBeLessThan(1);
    const dragged = project(moved(opening, RADIUS, W, H, from, to), W, H, grabbed);
    expect(Math.hypot(dragged.x - to.x, dragged.y - to.y)).toBeLessThan(1);
  });

  it('cannot go below the floor, past straight down, or out of the room', () => {
    expect(turned(opening, 0, -100).tilt).toBeGreaterThan(0.2);
    expect(turned(opening, 0, 100).tilt).toBeLessThan(Math.PI / 2);
    const low = turned(opening, 0, -100);
    const away = moved(low, RADIUS, W, H, { x: 600, y: 690 }, { x: 600, y: -5000 });
    expect(Math.hypot(away.target[0], away.target[1])).toBeLessThanOrEqual(RADIUS + 1e-6);
    expect(Number.isFinite(away.target[0])).toBe(true);
  });
});
