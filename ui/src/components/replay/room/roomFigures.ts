import type { RaidModel } from '../../../api/types';
import { NPC_GONE_MS } from '../playback';
import type { ShownUnit, StageUnit } from '../stageDraw';
import { type FigureModel, readFigure } from './figureFile';
import { bonePlaces, sizeOf } from './figurePose';
import { type Pose, fallsAtTheEnd, motionOf } from './motion';
import type { RoomPoint } from './orbit';
import { loadPacked } from './roomFile';
import type { ShownFigure } from './roomScene';
import type { Body } from './roomView';

/** Smaller bosses would get lost among the players' icons. */
const MIN_HEIGHT_YD = 5;
/** Spread wings make a unit no easier to aim at. */
const MAX_WIDTH_SHARE = 1 / 3;
const PLAYER_RING_YD = 1;

interface Figure {
  model: FigureModel;
  scale: number;
  body: Body;
  poseAt(t: number, fallenForMs: number | null): Pose;
  /** Whether it lies dead once a kill has ended. */
  diesInKill: boolean;
  fallMs: number;
  goneAfterMs: number;
}

type SizedModel = { model: FigureModel } & ReturnType<typeof sizeOf>;

function readSized(bytes: ArrayBuffer): SizedModel {
  const model = readFigure(bytes);
  return { model, ...sizeOf(model) };
}

export interface RoomFigures {
  /** `null` for a unit that has no model, or none yet. */
  bodyOf(actor: number): Body | null;
  readonly longestFallMs: number;
  /** From when `stage` is not shown any more. */
  goneAfterMs(stage: StageUnit): number;
  shown(units: ShownUnit[], t: number, fallenForMs: number | null, placeOf: (unit: ShownUnit) => RoomPoint): ShownFigure[];
}

interface RoomFiguresOptions {
  units: StageUnit[];
  /** By creature ID. */
  models: Record<string, RaidModel>;
  /** By class ID. */
  players: Record<string, RaidModel>;
  signal: AbortSignal;
  /** Throws when the model cannot be drawn. */
  addModel(actor: number, model: FigureModel): void;
  onLoaded(): void;
}

/** Loads the models of the bosses and players among `units`, each on its own; one that fails stays away. */
export function roomFigures({ units, models, players, signal, addModel, onLoaded }: RoomFiguresOptions): RoomFigures {
  const figures = new Map<number, Figure>();
  const files = new Map<string, Promise<SizedModel>>();
  const load = (file: string) => {
    const loading = files.get(file) ?? loadPacked(file, signal).then(readSized);
    files.set(file, loading);
    return loading;
  };

  for (const stage of units) {
    const { actor, kind, npcId, classId } = stage.unit;
    const listed = kind === 'player' ? players[classId ?? ''] : models[npcId ?? ''];
    if (!listed) continue;
    const add = (sized: SizedModel) => {
      if (signal.aborted) return;
      const figure = figureOf(stage, sized, listed.scale);
      addModel(actor, sized.model);
      figures.set(actor, figure);
      onLoaded();
    };
    load(listed.file).then(add).catch(() => {});
  }

  return {
    bodyOf: (actor) => figures.get(actor)?.body ?? null,
    get longestFallMs() {
      return Math.max(0, ...[...figures.values()].map(({ diesInKill, fallMs }) => (diesInKill ? fallMs : 0)));
    },
    goneAfterMs: (stage) => figures.get(stage.unit.actor)?.goneAfterMs ?? stage.goneAfterMs,
    shown: (shownUnits, t, fallenForMs, placeOf) =>
      shownUnits.flatMap((unit) => {
        const { actor } = unit.stage.unit;
        const figure = figures.get(actor);
        if (!figure) return [];
        const { model, scale, poseAt, diesInKill } = figure;
        const falling = diesInKill ? fallenForMs : null;
        const bones = bonePlaces(model, poseAt(t, falling), t, { at: placeOf(unit), facing: unit.at.facing, scale });
        return [{ actor, bones, dead: unit.at.dead || falling !== null }];
      }),
  };
}

function figureOf(stage: StageUnit, { model, height, halfWidth }: SizedModel, listedScale: number): Figure {
  const isPlayer = stage.unit.kind === 'player';
  const scale = isPlayer ? listedScale : Math.max(listedScale, MIN_HEIGHT_YD / height);
  const heightYd = height * scale;
  const halfWidthYd = Math.min(halfWidth * scale, heightYd * MAX_WIDTH_SHARE);
  const fallMs = model.clips.find(({ movement }) => movement === 'death')?.lengthMs ?? 0;
  const lastDeath = stage.deaths.at(-1);
  const staysDead = lastDeath?.until === null;
  return {
    model,
    scale,
    body: { heightYd, halfWidthYd, ringYd: isPlayer ? PLAYER_RING_YD : halfWidthYd },
    poseAt: motionOf(stage.track, stage.deaths, model.clips, scale),
    diesInKill: staysDead || fallsAtTheEnd(stage),
    fallMs,
    goneAfterMs: staysDead ? Math.max(stage.goneAfterMs, lastDeath.t + fallMs + NPC_GONE_MS) : stage.goneAfterMs,
  };
}
