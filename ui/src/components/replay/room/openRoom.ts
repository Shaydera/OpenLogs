import type { RaidRoom } from '../../../api/types';
import { raidRoomUrl } from '../../../gameData';
import type { StageCamera } from '../stageCamera';
import type { DrawPlates, StageIndex } from '../stageDraw';
import { floorMap } from './floorMap';
import { nameplates } from './nameplates';
import { readRoom, unzip } from './roomFile';
import { roomScene } from './roomScene';
import { roomCamera } from './roomView';

export interface RoomOptions {
  room: RaidRoom;
  masks: number[];
  index: StageIndex;
  /** More of the room can be drawn. */
  onChange(): void;
  /** The room is gone and has to be closed. */
  onLost(): void;
  signal: AbortSignal;
}

export interface OpenRoom {
  /** What `render` draws on; each opened room has its own. */
  canvas: HTMLCanvasElement;
  camera: StageCamera;
  /** Whether parts of the room are still on their way. */
  readonly loading: boolean;
  render(w: number, h: number, ratio: number): void;
  drawPlates: DrawPlates;
  dispose(): void;
}

function canDraw(): boolean {
  const probe = document.createElement('canvas').getContext('webgl2');
  probe?.getExtension('WEBGL_lose_context')?.loseContext();
  return probe !== null;
}

/** Loads a boss room. Rejects when that is not possible on this machine, the download fails or `signal` aborts it. */
export async function openRoom({ room, masks, index, onChange, onLost, signal }: RoomOptions): Promise<OpenRoom> {
  if (!canDraw()) throw new Error('WebGL 2 is not available');
  const response = await fetch(raidRoomUrl(room.file), { signal });
  if (!response.ok) throw new Error(`${room.file}: HTTP ${response.status}`);
  const meshes = readRoom(await unzip(await response.arrayBuffer()));
  signal.throwIfAborted();

  const camera = roomCamera(room, index, floorMap(meshes, room.radius));
  const canvas = document.createElement('canvas');
  let drawn = '';
  const redraw = () => {
    drawn = '';
    onChange();
  };
  const scene = roomScene(canvas, { meshes, masks: new Set(masks), level: camera.level, onChange: redraw, onLost });
  return {
    canvas,
    camera,
    get loading() {
      return scene.loading;
    },
    render(w, h, ratio) {
      // The room itself never moves, so only another view of it needs drawing.
      const wanted = JSON.stringify([camera.orbit, w, h, ratio]);
      if (wanted === drawn) return;
      drawn = wanted;
      scene.render(camera.orbit, w, h, ratio);
    },
    drawPlates: nameplates(),
    dispose: scene.dispose,
  };
}
