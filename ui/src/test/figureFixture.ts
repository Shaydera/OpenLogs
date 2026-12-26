import type { FigureModel } from '../components/replay/room/figureFile';

/** Two corners on one bone each: one at the floor, one 4 yd up on a bone that lies 2 yd up and turns a quarter to the west within the first second of its walk. */
export const figureFixture: FigureModel = {
  parts: [
    {
      mesh: {
        positions: new Uint16Array([0, 0, 0, 0, 0, 0, 65535, 0]),
        origin: [0, 0, 0],
        size: 4,
        normals: new Int8Array(8),
        uvs: [new Float32Array(4)],
        colors: new Uint8Array(8),
        weights: null,
        weightMap: null,
        indices: new Uint16Array([0, 1, 1]),
        textures: [7],
        mix: 'single',
        look: 'solid',
        twoSided: false,
        strength: 1,
        instances: null,
      },
      bones: new Uint8Array([0, 0, 0, 0, 1, 0, 0, 0]),
      shares: new Uint8Array([255, 0, 0, 0, 255, 0, 0, 0]),
    },
  ],
  skeleton: [
    { parent: null, pivot: [0, 0, 0] },
    { parent: 0, pivot: [0, 0, 2] },
  ],
  clips: [
    { movement: 'stand', lengthMs: 1000, yardsPerSecond: 0, tracks: [] },
    {
      movement: 'walk',
      lengthMs: 1000,
      yardsPerSecond: 2.5,
      tracks: [{ bone: 1, kind: 'turn', times: new Uint16Array([0, 1000]), values: new Int16Array([0, 0, 0, 32767, -23170, 0, 0, 23170]) }],
    },
    { movement: 'death', lengthMs: 3000, yardsPerSecond: 0, tracks: [{ bone: 0, kind: 'move', times: new Uint16Array([0]), values: new Float32Array([0, 0, -1]) }] },
  ],
  loops: [{ lengthMs: 200, tracks: [{ bone: 0, kind: 'scale', times: new Uint16Array([0, 100]), values: new Float32Array([1, 1, 1, 2, 1, 1]) }] }],
};
