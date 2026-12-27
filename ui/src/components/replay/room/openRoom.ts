import type { RaidModel, RaidRoom } from '../../../api/types';
import type { StageCamera } from '../stageCamera';
import { type DrawPlates, type ShownUnit, type StageIndex, withUnits } from '../stageDraw';
import { floorMap } from './floorMap';
import { nameplates } from './nameplates';
import { roomFigures } from './roomFigures';
import { loadPacked, readRoom } from './roomFile';
import { roomScene } from './roomScene';
import { type Body, roomCamera } from './roomView';

export interface RoomOptions {
  room: RaidRoom;
  masks: number[];
  /** By creature ID. */
  models: Record<string, RaidModel>;
  /** By class ID. */
  players: Record<string, RaidModel>;
  index: StageIndex;
  /** More of the room can be drawn. */
  onChange(): void;
  /** The room is gone and has to be closed. */
  onLost(): void;
  signal: AbortSignal;
}

export interface RoomFrame {
  w: number;
  h: number;
  ratio: number;
  t: number;
  /** Those with a model are drawn as it. */
  units: ShownUnit[];
  /** How long ago the pull ended, `null` before that. */
  endedForMs: number | null;
  isKill: boolean;
}

export interface OpenRoom {
  /** What `render` draws on; each opened room has its own. */
  canvas: HTMLCanvasElement;
  camera: StageCamera;
  /** The index it was opened with, but each unit stays until its model has fallen. */
  readonly index: StageIndex;
  /** Whether parts of the room are still on their way. */
  readonly loading: boolean;
  render(frame: RoomFrame): void;
  /** `null` for a unit that is not shown as a model. */
  bodyOf(actor: number): Body | null;
  /** For how long after the end of a kill something moves. */
  readonly longestFallMs: number;
  drawPlates: DrawPlates;
  dispose(): void;
}

function canDraw(): boolean {
  const probe = document.createElement('canvas').getContext('webgl2');
  probe?.getExtension('WEBGL_lose_context')?.loseContext();
  return probe !== null;
}

/** Loads a boss room. Rejects when that is not possible on this machine, the download fails or `signal` aborts it. */
export async function openRoom({ room, masks, models, players, index, onChange, onLost, signal }: RoomOptions): Promise<OpenRoom> {
  if (!canDraw()) throw new Error('WebGL 2 is not available');
  const model = readRoom(await loadPacked(room.file, signal));
  signal.throwIfAborted();

  const canvas = document.createElement('canvas');
  let drawn = '';
  const redraw = () => {
    drawn = '';
    onChange();
  };
  let shownIndex = index;
  const figures = roomFigures({
    units: index.units,
    models,
    players,
    signal,
    addModel: (actor, model) => scene.addModel(actor, model),
    onLoaded() {
      shownIndex = withUnits(index, index.units.map((stage) => ({ ...stage, goneAfterMs: figures.goneAfterMs(stage) })));
      redraw();
    },
  });
  const camera = roomCamera(room, index, floorMap(model, room.radius), figures.bodyOf);
  const scene = roomScene(canvas, { meshes: model.meshes, masks: new Set(masks), level: camera.level, onChange: redraw, onLost });
  return {
    canvas,
    camera,
    get index() {
      return shownIndex;
    },
    get loading() {
      return scene.loading;
    },
    render({ w, h, ratio, t, units, endedForMs: sinceEndMs, isKill }) {
      const endedForMs = sinceEndMs && Math.min(sinceEndMs, figures.longestFallMs);
      const shown = units.filter(({ stage }) => figures.bodyOf(stage.unit.actor));
      // Only figures ever move in the room, so without one of them only another view needs drawing.
      const moment = shown.length > 0 && [t, `${endedForMs}`, isKill, shown.map(({ stage }) => stage.unit.actor)];
      const wanted = JSON.stringify([camera.orbit, w, h, ratio, moment]);
      if (wanted === drawn) return;
      drawn = wanted;
      const bodies = figures.shown(shown, { t, endedForMs, isKill }, (unit) => camera.placeOf(unit, t));
      scene.render(camera.orbit, bodies, w, h, ratio);
    },
    bodyOf: figures.bodyOf,
    get longestFallMs() {
      return figures.longestFallMs;
    },
    drawPlates: nameplates(),
    dispose: scene.dispose,
  };
}
