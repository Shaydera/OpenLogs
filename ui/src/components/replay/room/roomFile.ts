import { raidRoomUrl } from '../../../gameData';

export type RoomMix = 'single' | 'overlay' | 'weights' | 'ground';
export type RoomLook = 'solid' | 'cutOut' | 'blend' | 'glow' | 'liquid';

/** Triangles of a room that look alike. Places are in yards from the room's centre and floor: x north, y west, z up. */
export interface RoomMesh {
  /** Four per vertex, the last one unused: steps of `size` / 65535 from `origin`. */
  positions: Uint16Array<ArrayBuffer>;
  origin: [x: number, y: number, z: number];
  size: number;
  /** Four per vertex, the last one unused. */
  normals: Int8Array<ArrayBuffer>;
  /** Two per vertex for each texture; the `ground`'s textures share one. */
  uvs: Float32Array<ArrayBuffer>[];
  /** Per vertex red, green and blue, 127 for a texture shown as it is, and how much of an `overlay`'s first texture covers the second. */
  colors: Uint8Array<ArrayBuffer>;
  /** Four per vertex: how strong each texture is. */
  weights: Uint8Array<ArrayBuffer> | null;
  /** The same for the `ground`, as an image of `WEIGHT_MAP_SIDE` squared. */
  weightMap: Uint8Array<ArrayBuffer> | null;
  indices: Uint16Array<ArrayBuffer> | Uint32Array<ArrayBuffer>;
  /** `null` for a layer without a texture. */
  textures: (number | null)[];
  mix: RoomMix;
  look: RoomLook;
  twoSided: boolean;
  /** 0 to 1: how much of a `blend` or `glow` shows. */
  strength: number;
  /** Twelve per instance: the rows of a 3 × 4 matrix. */
  instances: Float32Array<ArrayBuffer> | null;
}

export const WEIGHT_MAP_SIDE = 64;

type SameInFile = Pick<RoomMesh, 'origin' | 'size' | 'textures' | 'mix' | 'look' | 'twoSided' | 'strength'>;

/** Offsets are in bytes from the start of the data. */
export interface MeshHeader extends SameInFile {
  vertices: number;
  position: number;
  normal: number;
  uvs: number[];
  color: number;
  weights: number | null;
  weightMap: number | null;
  indices: number;
  count: number;
  wide: boolean;
  instances: number | null;
  instanceCount: number;
}

/** Downloads and unzips a file that `openlogs-cli export-raid-rooms` wrote. */
export async function loadPacked(file: string, signal: AbortSignal): Promise<ArrayBuffer> {
  const response = await fetch(raidRoomUrl(file), { signal });
  if (!response.ok) throw new Error(`${file}: HTTP ${response.status}`);
  const zipped = await response.blob();
  return new Response(zipped.stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
}

/** The header of an unzipped file that `openlogs-cli export-raid-rooms` wrote, and where its data starts. */
export function readPacked<Header>(bytes: ArrayBuffer): { header: Header; data: number } {
  const headerLength = new DataView(bytes).getUint32(0, true);
  return { header: JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 4, headerLength))), data: 4 + headerLength };
}

export function readRoom(bytes: ArrayBuffer): RoomMesh[] {
  const { header, data } = readPacked<{ meshes: MeshHeader[] }>(bytes);
  return header.meshes.map((mesh) => readMesh(bytes, data, mesh));
}

export function readMesh(bytes: ArrayBuffer, data: number, { origin, size, textures, mix, look, twoSided, strength, vertices, ...at }: MeshHeader): RoomMesh {
  return {
    origin,
    size,
    textures,
    mix,
    look,
    twoSided,
    strength,
    positions: new Uint16Array(bytes, data + at.position, vertices * 4),
    normals: new Int8Array(bytes, data + at.normal, vertices * 4),
    uvs: at.uvs.map((uv) => new Float32Array(bytes, data + uv, vertices * 2)),
    colors: new Uint8Array(bytes, data + at.color, vertices * 4),
    weights: at.weights === null ? null : new Uint8Array(bytes, data + at.weights, vertices * 4),
    weightMap: at.weightMap === null ? null : new Uint8Array(bytes, data + at.weightMap, WEIGHT_MAP_SIDE * WEIGHT_MAP_SIDE * 4),
    indices: at.wide ? new Uint32Array(bytes, data + at.indices, at.count) : new Uint16Array(bytes, data + at.indices, at.count),
    instances: at.instances === null ? null : new Float32Array(bytes, data + at.instances, at.instanceCount * 12),
  };
}
