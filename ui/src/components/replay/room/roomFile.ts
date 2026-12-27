import { raidRoomUrl } from '../../../gameData';

export type RoomMix = 'single' | 'overlay' | 'weights' | 'ground';
export type RoomLook = 'solid' | 'cutOut' | 'blend' | 'glow' | 'liquid';

/** Triangles in yards from the room's centre and floor: x north, y west, z up. */
export interface RoomShape {
  /** Four per vertex, the last one unused: steps of `size` / 65535 from `origin`. */
  positions: Uint16Array<ArrayBuffer>;
  origin: [x: number, y: number, z: number];
  size: number;
  indices: Uint16Array<ArrayBuffer> | Uint32Array<ArrayBuffer>;
}

/** Triangles of a room that look alike. */
export interface RoomMesh extends RoomShape {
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

export interface RoomModel {
  meshes: RoomMesh[];
  /** What the game lets units walk on in the room's buildings; it is not drawn. */
  floor: RoomShape | null;
}

export const WEIGHT_MAP_SIDE = 64;

type SameInFile = Pick<RoomMesh, 'textures' | 'mix' | 'look' | 'twoSided' | 'strength'>;

/** Offsets are in bytes from the start of the data. */
interface ShapeHeader extends Pick<RoomShape, 'origin' | 'size'> {
  vertices: number;
  position: number;
  indices: number;
  count: number;
  wide: boolean;
}

export interface MeshHeader extends ShapeHeader, SameInFile {
  normal: number;
  uvs: number[];
  color: number;
  weights: number | null;
  weightMap: number | null;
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

export function readRoom(bytes: ArrayBuffer): RoomModel {
  const { header, data } = readPacked<{ meshes: MeshHeader[]; floor: ShapeHeader | null }>(bytes);
  return {
    meshes: header.meshes.map((mesh) => readMesh(bytes, data, mesh)),
    floor: header.floor && readShape(bytes, data, header.floor),
  };
}

function readShape(bytes: ArrayBuffer, data: number, { origin, size, vertices, position, indices, count, wide }: ShapeHeader): RoomShape {
  return {
    origin,
    size,
    positions: new Uint16Array(bytes, data + position, vertices * 4),
    indices: wide ? new Uint32Array(bytes, data + indices, count) : new Uint16Array(bytes, data + indices, count),
  };
}

export function readMesh(bytes: ArrayBuffer, data: number, header: MeshHeader): RoomMesh {
  const { textures, mix, look, twoSided, strength, vertices, ...at } = header;
  return {
    ...readShape(bytes, data, header),
    textures,
    mix,
    look,
    twoSided,
    strength,
    normals: new Int8Array(bytes, data + at.normal, vertices * 4),
    uvs: at.uvs.map((uv) => new Float32Array(bytes, data + uv, vertices * 2)),
    colors: new Uint8Array(bytes, data + at.color, vertices * 4),
    weights: at.weights === null ? null : new Uint8Array(bytes, data + at.weights, vertices * 4),
    weightMap: at.weightMap === null ? null : new Uint8Array(bytes, data + at.weightMap, WEIGHT_MAP_SIDE * WEIGHT_MAP_SIDE * 4),
    instances: at.instances === null ? null : new Float32Array(bytes, data + at.instances, at.instanceCount * 12),
  };
}
