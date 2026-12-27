import type { ClipLength } from './motion';
import type { RoomPoint } from './orbit';
import { type MeshHeader, type RoomMesh, readMesh, readPacked } from './roomFile';

export interface BoneTrack {
  bone: number;
  kind: 'move' | 'turn' | 'scale';
  /** Milliseconds. */
  times: Uint16Array<ArrayBuffer>;
  /** For a `turn` four per time, a quaternion in steps of 1 / 32767 with the real part last; else three. */
  values: Int16Array<ArrayBuffer> | Float32Array<ArrayBuffer>;
}

export interface FigureClip extends ClipLength {
  tracks: BoneTrack[];
}

export interface FigurePart {
  mesh: RoomMesh;
  /** Four per vertex: indices into the skeleton. */
  bones: Uint8Array<ArrayBuffer>;
  /** Four per vertex: how much of 255 each bone moves it. */
  shares: Uint8Array<ArrayBuffer>;
}

/** Places are in yards of the model: x where it looks, z up. */
export interface FigureModel {
  parts: FigurePart[];
  /** Parents stand before their children. */
  skeleton: { parent: number | null; pivot: RoomPoint }[];
  clips: FigureClip[];
  /** What goes on beside every clip, again and again. */
  loops: { lengthMs: number; tracks: BoneTrack[] }[];
}

/** Offsets are in bytes from the start of the data. */
interface TrackHeader extends Pick<BoneTrack, 'bone' | 'kind'> {
  keys: number;
  times: number;
  values: number;
}

interface FigureHeader extends Pick<FigureModel, 'skeleton'> {
  meshes: (MeshHeader & { bones: number; boneShares: number })[];
  clips: (ClipLength & { tracks: TrackHeader[] })[];
  loops: { lengthMs: number; tracks: TrackHeader[] }[];
}

export function readFigure(bytes: ArrayBuffer): FigureModel {
  const { header, data } = readPacked<FigureHeader>(bytes);
  const readTrack = ({ bone, kind, keys, times, values }: TrackHeader): BoneTrack => ({
    bone,
    kind,
    times: new Uint16Array(bytes, data + times, keys),
    values: kind === 'turn' ? new Int16Array(bytes, data + values, keys * 4) : new Float32Array(bytes, data + values, keys * 3),
  });
  return {
    parts: header.meshes.map(({ bones, boneShares, ...mesh }) => ({
      mesh: readMesh(bytes, data, mesh),
      bones: new Uint8Array(bytes, data + bones, mesh.vertices * 4),
      shares: new Uint8Array(bytes, data + boneShares, mesh.vertices * 4),
    })),
    skeleton: header.skeleton,
    clips: header.clips.map((clip) => ({ ...clip, tracks: clip.tracks.map(readTrack) })),
    loops: header.loops.map((loop) => ({ ...loop, tracks: loop.tracks.map(readTrack) })),
  };
}
