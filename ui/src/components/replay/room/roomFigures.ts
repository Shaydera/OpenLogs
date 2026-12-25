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
/** Spread wings make a boss no easier to aim at. */
const MAX_WIDTH_SHARE = 1 / 3;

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
  signal: AbortSignal;
  /** Throws when the model cannot be drawn. */
  addModel(actor: number, model: FigureModel): void;
  onLoaded(): void;
}

/** Loads the models of the bosses among `units`, each on its own; one that fails stays away. */
export function roomFigures({ units, models, signal, addModel, onLoaded }: RoomFiguresOptions): RoomFigures {
  const figures = new Map<number, Figure>();
  const files = new Map<string, Promise<FigureModel>>();
  const load = (file: string) => {
    const loading = files.get(file) ?? loadPacked(file, signal).then(readFigure);
    files.set(file, loading);
    return loading;
  };

  for (const stage of units) {
    const { actor, npcId } = stage.unit;
    const listed = npcId === null ? undefined : models[npcId];
    if (!listed) continue;
    const add = (model: FigureModel) => {
      if (signal.aborted) return;
      const figure = figureOf(stage, model, listed.scale);
      addModel(actor, model);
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

function figureOf(stage: StageUnit, model: FigureModel, listedScale: number): Figure {
  const { height, halfWidth } = sizeOf(model);
  const scale = Math.max(listedScale, MIN_HEIGHT_YD / height);
  const heightYd = height * scale;
  const fallMs = model.clips.find(({ movement }) => movement === 'death')?.lengthMs ?? 0;
  const lastDeath = stage.deaths.at(-1);
  const staysDead = lastDeath?.until === null;
  return {
    model,
    scale,
    body: { heightYd, halfWidthYd: Math.min(halfWidth * scale, heightYd * MAX_WIDTH_SHARE) },
    poseAt: motionOf(stage.track, stage.deaths, model.clips, scale),
    diesInKill: staysDead || fallsAtTheEnd(stage),
    fallMs,
    goneAfterMs: staysDead ? Math.max(stage.goneAfterMs, lastDeath.t + fallMs + NPC_GONE_MS) : stage.goneAfterMs,
  };
}
