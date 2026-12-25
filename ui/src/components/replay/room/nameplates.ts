import type { ReplayUnit } from '../../../api/types';
import { formatAmount, formatPercent } from '../../../i18n/format';
import { healthAt, powerOn } from '../playback';
import { type StageColors, stageFont } from '../stageColors';
import { type DrawPlates, type PlacedUnit, type StageFrame, UNIT_PX, unitColor } from '../stageDraw';

type PlateKind = Exclude<ReplayUnit['kind'], 'pet'>;

interface Plate {
  unit: PlacedUnit;
  actor: number;
  kind: PlateKind;
  /** The middle of the plate. */
  x: number;
  bottom: number;
  width: number;
  /** With the name. */
  height: number;
  /** The highest lies on top. */
  rank: number;
}

const BAR: Record<PlateKind, { width: number; height: number }> = { player: { width: 76, height: 7 }, boss: { width: 150, height: 13 }, add: { width: 64, height: 5 } };
const MANA_PX = 2;
const MANA_GAP_PX = 2;
const NAME_PX = 15;
const NAME_GAP_PX = 4;
const PLAYER_NAME_MAX_PX = 110;
const BOSS_NAME_MAX_PX = 106;
const CROSS_PX = 4;
const CROSS_GAP_PX = 9;
/** Above the icon and its selection ring. */
const ICON_GAP_PX = 9;
const DEAD_ALPHA = 0.55;

/** Nameplates above the units' icons. They overlap rather than move aside, which would make them jump around while units walk. */
export function nameplates(): DrawPlates {
  const shortened = new Map<string, string>();

  return (ctx, frame, units) => {
    const plates = units.flatMap((unit) => plateOf(frame, unit) ?? []).sort((a, b) => a.rank - b.rank || b.actor - a.actor);
    for (const plate of plates) drawPlate(ctx, frame, plate, shortened);
    return {
      hit({ x, y }) {
        const under = plates.findLast((plate) => Math.abs(x - plate.x) <= plate.width / 2 && y <= plate.bottom + 1 && y >= plate.bottom - plate.height);
        return under?.actor ?? null;
      },
    };
  };
}

const manaOf = ({ stage, dead }: PlacedUnit, t: number) => (dead || !stage.mana ? null : powerOn(stage.mana, t));

function plateOf({ t, view, selected, highlight }: StageFrame, unit: PlacedUnit): Plate | null {
  const { actor, kind } = unit.stage.unit;
  if (kind === 'pet' || unit.sx < 0 || unit.sx > view.w || unit.sy < 0 || unit.sy > view.h) return null;
  const { width, height } = BAR[kind];
  return {
    unit,
    actor,
    kind,
    x: Math.round(unit.sx),
    bottom: Math.round(unit.sy) - (unit.body ? 0 : UNIT_PX[kind] / 2) - ICON_GAP_PX,
    width,
    height: height + (manaOf(unit, t) ? MANA_GAP_PX + MANA_PX : 0) + (kind === 'add' ? 0 : NAME_PX),
    rank: actor === selected ? 3 : highlight?.has(actor) ? 2 : kind === 'boss' ? 1 : kind === 'player' ? 0 : -1,
  };
}

function drawPlate(ctx: CanvasRenderingContext2D, frame: StageFrame, { unit, actor, kind, x, bottom }: Plate, shortened: Map<string, string>) {
  const { colors, t, selected, highlight } = frame;
  const { stage, dead } = unit;
  const bar = BAR[kind];
  const mana = manaOf(unit, t);
  const left = Math.round(x - bar.width / 2);
  const top = bottom - bar.height - (mana ? MANA_GAP_PX + MANA_PX : 0);
  const health = stage.health && healthAt(stage.health, t);
  const share = dead ? 0 : health && health.max > 0 ? health.current / health.max : null;

  ctx.save();
  ctx.globalAlpha = (dead ? DEAD_ALPHA : unit.stale ? 0.6 : 1) * (highlight && !highlight.has(actor) && actor !== selected ? 0.35 : 1);
  if (share !== null) {
    if (actor === selected) {
      ctx.fillStyle = colors.accent;
      ctx.fillRect(left - 2, top - 2, bar.width + 4, bar.height + 4);
    }
    const fill = kind === 'boss' ? colors.bossHealth : kind === 'add' ? colors.addHealth : unitColor(stage, colors);
    drawBar(ctx, colors, left, top, bar.width, bar.height, share, fill);
    if (mana) drawBar(ctx, colors, left, top + bar.height + MANA_GAP_PX, bar.width, MANA_PX, mana.current / mana.max, colors.mana);
  }
  if (kind !== 'add') {
    const baseline = top - NAME_GAP_PX;
    ctx.textBaseline = 'alphabetic';
    ctx.lineJoin = 'round';
    ctx.font = stageFont(600, kind === 'boss' ? 13 : 12, colors.fontText);
    const name = shortName(ctx, stage.label, kind === 'boss' ? BOSS_NAME_MAX_PX : PLAYER_NAME_MAX_PX, shortened);
    if (kind === 'boss') {
      outlined(ctx, colors, name, left, baseline, 'left');
      if (share !== null) outlined(ctx, colors, formatPercent(share * 100), left + bar.width, baseline, 'right');
      if (health && !dead) {
        ctx.font = stageFont(600, 11, colors.fontText);
        outlined(ctx, colors, formatAmount(health.current), x, top + bar.height - 3, 'center');
      }
    } else {
      outlined(ctx, colors, name, x, baseline, 'center');
      if (stage.healer) drawCross(ctx, colors, x - ctx.measureText(name).width / 2 - CROSS_GAP_PX, baseline - CROSS_PX);
    }
  }
  ctx.restore();
}

function drawBar(ctx: CanvasRenderingContext2D, colors: StageColors, x: number, y: number, w: number, h: number, share: number, fill: string) {
  ctx.fillStyle = colors.plot;
  ctx.fillRect(x - 1, y - 1, w + 2, h + 2);
  ctx.fillStyle = colors.barTrack;
  ctx.fillRect(x, y, w, h);
  ctx.fillStyle = fill;
  ctx.fillRect(x, y, Math.round(w * Math.min(1, Math.max(0, share))), h);
}

function outlined(ctx: CanvasRenderingContext2D, colors: StageColors, text: string, x: number, y: number, align: CanvasTextAlign) {
  ctx.textAlign = align;
  ctx.lineWidth = 3;
  ctx.strokeStyle = colors.plot;
  ctx.strokeText(text, x, y);
  ctx.fillStyle = colors.text;
  ctx.fillText(text, x, y);
}

function drawCross(ctx: CanvasRenderingContext2D, colors: StageColors, x: number, y: number) {
  ctx.beginPath();
  ctx.moveTo(x - CROSS_PX, y);
  ctx.lineTo(x + CROSS_PX, y);
  ctx.moveTo(x, y - CROSS_PX);
  ctx.lineTo(x, y + CROSS_PX);
  ctx.strokeStyle = colors.plot;
  ctx.lineWidth = 5;
  ctx.stroke();
  ctx.strokeStyle = colors.healer;
  ctx.lineWidth = 2.5;
  ctx.stroke();
}

function shortName(ctx: CanvasRenderingContext2D, name: string, maxPx: number, shortened: Map<string, string>): string {
  const known = shortened.get(name);
  if (known !== undefined) return known;
  const letters = [...name];
  let short = name;
  while (letters.length > 1 && ctx.measureText(short).width > maxPx) {
    letters.pop();
    short = `${letters.join('').trimEnd()}…`;
  }
  shortened.set(name, short);
  return short;
}
