import { expect, it } from 'vitest';
import { readRoom } from './roomFile';

function roomBytes(meshes: object[], data: Uint8Array): ArrayBuffer {
  const json = new TextEncoder().encode(JSON.stringify({ meshes }));
  const headerLength = Math.ceil(json.length / 4) * 4;
  const bytes = new Uint8Array(4 + headerLength + data.length).fill(0x20);
  new DataView(bytes.buffer).setUint32(0, headerLength, true);
  bytes.set(json, 4);
  bytes.set(data, 4 + headerLength);
  return bytes.buffer;
}

it('a room file gives back its meshes', () => {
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

  const [mesh] = readRoom(roomBytes([header], data));

  expect(mesh).toMatchObject({ origin: [-5, 5, 2], size: 10, textures: [77], look: 'solid', weights: null, instances: null });
  expect([...mesh.positions.slice(4, 7)]).toEqual([65535, 0, 0]);
  expect([...mesh.normals.slice(0, 3)]).toEqual([0, 0, 127]);
  expect([...mesh.uvs[0]]).toEqual([0, 0, 1, 0, 0, 1]);
  expect([...mesh.indices]).toEqual([0, 1, 2]);
});
