import type { RoomLook, RoomModel, RoomShape } from './roomFile';

/** Heights of what one can stand on, in yards from the room's centre and floor. */
export interface FloorMap {
  heightAt(x: number, y: number): number | null;
}

const CELL_YD = 0.5;
/** Anything further from the room's floor is a roof or a chasm. */
const REACH_YD = 60;
const STANDABLE: ReadonlySet<RoomLook> = new Set(['solid', 'cutOut', 'liquid']);
/** A solid surface less than this above the floor covers it. */
const COVER_YD = 1;
/** A greater difference within one cell is a ledge, not a slope. */
const LEDGE_YD = 3;
/** Lets a point on the edge between two triangles belong to both. */
const EDGE = -1e-6;

/**
 * Where surfaces lie above each other, the one nearest to the room's floor counts, or what covers that one.
 * What one only sees in a building, such as a grate and the shaft below it, counts where nothing there can be walked on.
 */
export function floorMap({ meshes, floor }: RoomModel, radius: number): FloorMap {
  const side = Math.floor((2 * radius) / CELL_YD) + 1;

  const overCells = ({ positions, origin, size, indices, look }: RoomShape & { look?: RoomLook }, visit: (cell: number, z: number) => void) => {
    const step = size / 65535;
    const column = (vertex: number) => (origin[0] + positions[vertex * 4] * step + radius) / CELL_YD;
    const row = (vertex: number) => (origin[1] + positions[vertex * 4 + 1] * step + radius) / CELL_YD;
    const height = (vertex: number) => origin[2] + positions[vertex * 4 + 2] * step;

    for (let i = 0; i < indices.length; i += 3) {
      const [a, b, c] = [indices[i], indices[i + 1], indices[i + 2]];
      const [ax, bx, cx] = [column(a), column(b), column(c)];
      const [ay, by, cy] = [row(a), row(b), row(c)];
      const area = (ax - cx) * (by - cy) - (bx - cx) * (ay - cy);
      const facesUp = area > 0;
      if (area === 0 || (!facesUp && look !== 'liquid')) continue;
      const [az, bz, cz] = [height(a), height(b), height(c)];
      const lastRow = Math.min(side - 1, Math.floor(Math.max(ay, by, cy)));
      const lastColumn = Math.min(side - 1, Math.floor(Math.max(ax, bx, cx)));
      for (let y = Math.max(0, Math.ceil(Math.min(ay, by, cy))); y <= lastRow; y++) {
        for (let x = Math.max(0, Math.ceil(Math.min(ax, bx, cx))); x <= lastColumn; x++) {
          const u = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / area;
          const v = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / area;
          const w = 1 - u - v;
          if (u < EDGE || v < EDGE || w < EDGE) continue;
          const z = u * az + v * bz + w * cz;
          visit(y * side + x, z);
        }
      }
    }
  };

  const nearestOf = (shapes: RoomShape[]) => {
    const nearest = new Float32Array(side * side).fill(NaN);
    for (const shape of shapes) {
      overCells(shape, (cell, z) => {
        if (Math.abs(z) < REACH_YD && !(Math.abs(nearest[cell]) <= Math.abs(z))) nearest[cell] = z;
      });
    }
    return nearest;
  };

  const standable = meshes.filter(({ look, instances }) => !instances && STANDABLE.has(look));
  const unseen = floor ? [floor] : [];
  const walkable = [...unseen, ...standable.filter(({ mix }) => mix === 'ground')];
  const walked = nearestOf(walkable);
  const walkedOrSwum = nearestOf([...walkable, ...standable.filter(({ look }) => look === 'liquid')]);
  const nearest = nearestOf(standable).map((seen, cell) => (Number.isNaN(walked[cell]) ? seen : walkedOrSwum[cell]));
  const heights = nearest.slice();
  for (const shape of [...unseen, ...standable.filter(({ look }) => look !== 'liquid')]) {
    overCells(shape, (cell, z) => {
      if (z > heights[cell] && z < nearest[cell] + COVER_YD) heights[cell] = z;
    });
  }

  const at = (column: number, row: number): number | null => {
    if (column < 0 || row < 0 || column >= side || row >= side) return null;
    const height = heights[row * side + column];
    return Number.isNaN(height) ? null : height;
  };

  return {
    heightAt(x, y) {
      const [column, row] = [(x + radius) / CELL_YD, (y + radius) / CELL_YD];
      const nearest = at(Math.round(column), Math.round(row));
      if (nearest === null) return null;
      const [left, low] = [Math.floor(column), Math.floor(row)];
      const [across, up] = [column - left, row - low];
      const corners = [at(left, low), at(left + 1, low), at(left, low + 1), at(left + 1, low + 1)].map((height) => height ?? nearest);
      if (Math.max(...corners) - Math.min(...corners) > LEDGE_YD) return nearest;
      const [a, b, c, d] = corners;
      return (a + (b - a) * across) * (1 - up) + (c + (d - c) * across) * up;
    },
  };
}
