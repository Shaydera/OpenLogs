import { expect, it } from 'vitest';
import { packedFile } from '../../../test/packedFile';
import { readFigure } from './figureFile';

it('a figure file gives back its mesh, bones and movements', () => {
  const data = new Uint8Array(108);
  data.set(new Uint8Array(new Uint16Array([0, 100, 900]).buffer), 0);
  data.set(new Uint8Array(new Int16Array([0, 0, 0, 32767]).buffer), 8);
  data.set([1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0], 84);
  data.set([255, 0, 0, 0, 100, 155, 0, 0, 255, 0, 0, 0], 96);
  const mesh = {
    vertices: 3, position: 0, origin: [0, 0, 0], size: 10, normal: 0, uvs: [0], color: 0, weights: null, weightMap: null, indices: 0, count: 3,
    wide: false, textures: [77], mix: 'single', look: 'solid', twoSided: false, strength: 1, instances: null, instanceCount: 0, bones: 84, boneShares: 96,
  };
  const turn = { bone: 1, kind: 'turn', keys: 3, times: 0, values: 8 };
  const header = {
    meshes: [mesh],
    skeleton: [{ parent: null, pivot: [0, 0, 0] }, { parent: 0, pivot: [0, 0, 2] }],
    clips: [{ movement: 'stand', lengthMs: 900, yardsPerSecond: 0, tracks: [turn] }],
    loops: [{ lengthMs: 200, tracks: [{ bone: 0, kind: 'move', keys: 1, times: 0, values: 36 }] }],
  };

  const figure = readFigure(packedFile(header, data));

  expect(figure.parts[0].mesh.textures).toEqual([77]);
  expect([...figure.parts[0].bones.slice(4, 8)]).toEqual([0, 1, 0, 0]);
  expect([...figure.parts[0].shares.slice(4, 8)]).toEqual([100, 155, 0, 0]);
  expect(figure.skeleton[1]).toEqual({ parent: 0, pivot: [0, 0, 2] });
  expect(figure.clips[0]).toMatchObject({ movement: 'stand', lengthMs: 900 });
  expect([...figure.clips[0].tracks[0].times]).toEqual([0, 100, 900]);
  expect([...figure.clips[0].tracks[0].values.slice(0, 4)]).toEqual([0, 0, 0, 32767]);
  expect(figure.loops[0].tracks[0].values).toHaveLength(3);
});
