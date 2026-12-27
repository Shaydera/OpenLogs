import { expect, it } from 'vitest';
import { packedFile } from '../../../test/packedFile';
import { readRoom } from './roomFile';

it('a room file gives back its meshes and its floor', () => {
  const data = new Uint8Array(24 + 12 + 24 + 12 + 8);
  data.set(new Uint8Array(new Uint16Array([0, 0, 0, 0, 65535, 0, 0, 0, 0, 65535, 0, 0]).buffer), 0);
  data.set(new Uint8Array(new Int8Array([0, 0, 127, 0, 0, 0, 127, 0, 0, 0, 127, 0]).buffer), 24);
  data.set(new Uint8Array(new Float32Array([0, 0, 1, 0, 0, 1]).buffer), 36);
  data.set(new Uint8Array(12).fill(127), 60);
  data.set(new Uint8Array(new Uint16Array([0, 1, 2]).buffer), 72);
  const header = {
    vertices: 3, position: 0, origin: [-5, 5, 2], size: 10, normal: 24, uvs: [36], color: 60, weights: null, weightMap: null,
    indices: 72, count: 3, wide: false, textures: [77], mix: 'single', look: 'solid', twoSided: false, strength: 1, instances: null, instanceCount: 0,
  };

  const shape = { vertices: 3, position: 0, origin: [-5, 5, 1], size: 10, indices: 72, count: 3, wide: false };

  const { meshes: [mesh], floor } = readRoom(packedFile({ meshes: [header], floor: shape }, data));

  expect(mesh).toMatchObject({ origin: [-5, 5, 2], size: 10, textures: [77], look: 'solid', weights: null, instances: null });
  expect([...mesh.positions.slice(4, 7)]).toEqual([65535, 0, 0]);
  expect([...mesh.normals.slice(0, 3)]).toEqual([0, 0, 127]);
  expect([...mesh.uvs[0]]).toEqual([0, 0, 1, 0, 0, 1]);
  expect([...mesh.indices]).toEqual([0, 1, 2]);
  expect(floor).toMatchObject({ origin: [-5, 5, 1], size: 10 });
  expect([...floor!.positions.slice(4, 7)]).toEqual([65535, 0, 0]);
  expect([...floor!.indices]).toEqual([0, 1, 2]);
  expect(readRoom(packedFile({ meshes: [], floor: null }, data)).floor).toBeNull();
});
