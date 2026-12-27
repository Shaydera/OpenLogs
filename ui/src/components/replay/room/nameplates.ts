import type { ReplayUnit } from '../../../api/types';
import { formatAmount, formatPercent, formatSeconds } from '../../../i18n/format';
import { spellIcon } from '../../../icons';
import { spellName } from '../../overview/players';
import { type PlateCast, healthAt, plateCastAt, powerOn } from '../playback';
import { type StageColors, stageFont } from '../stageColors';
import { type DrawPlates, type PlacedUnit, type StageFrame, UNIT_PX, drawImageCover, unitColor } from '../stageDraw';

type PlateKind = Exclude<ReplayUnit['kind'], 'pet'>;

interface Plate {
  unit: PlacedUnit;
  actor: number;
  kind: PlateKind;
  /** The middle of the health bar. */
  x: number;
  left: number;
  right: number;
  /** Of the health and mana bars; the slot for casts is below. */
  bottom: number;
  /** With the name. */
  height: number;
  /** The highest lies on top. */
  rank: number;
  cast: PlateCast | null;
}

const BAR: Record<PlateKind, { width: number; height: number; cast: number }> = {
  player: { width: 76, height: 7, cast: 12 },
  boss: { width: 150, height: 13, cast: 15 },
  add: { width: 64, height: 5, cast: 11 },
};
const MANA_PX = 2;
const MANA_GAP_PX = 2;
const NAME_PX = 15;
const NAME_GAP_PX = 4;
/** As tall as a player's name and health bar. */
const SPEC_PX = NAME_PX + BAR.player.height;
const SPEC_GAP_PX = 3;
const PLAYER_NAME_MAX_PX = 110;
const BOSS_NAME_MAX_PX = 106;
const CAST_GAP_PX = 3;
const CAST_ICON_GAP_PX = 2;
const CAST_TEXT_PAD_PX = 2;
const CAST_TIME_PX = 34;
const INSTANT_NAME_MIN_PX = 92;
const CROSS_PX = 4;
const CROSS_GAP_PX = 9;
/** Above the icon and its selection ring. */
const ICON_GAP_PX = 9;
const STAGE_EDGE_GAP_PX = 4;
const DEAD_ALPHA = 0.55;

const castSlotPx = (kind: PlateKind, casts: boolean) => (casts ? CAST_GAP_PX + BAR[kind].cast : 0);

/** The room a boss's nameplate needs above the point it belongs to. */
export const bossPlateRoomPx = (casts: boolean) => ICON_GAP_PX + castSlotPx('boss', casts) + MANA_PX + MANA_GAP_PX + BAR.boss.height + NAME_PX + STAGE_EDGE_GAP_PX;

/** Nameplates above the units' icons. They overlap rather than move aside, which would make them jump around while units walk. */
export function nameplates(): DrawPlates {
  const shortened = new Map<string, string>();

  return (ctx, frame, units) => {
    const plates = units.flatMap((unit) => plateOf(frame, unit) ?? []).sort((a, b) => a.rank - b.rank || b.actor - a.actor);
    for (const plate of plates) drawPlate(ctx, frame, plate, shortened);
    return {
      hit({ x, y }) {
        const under = plates.findLast((plate) => x >= plate.left && x <= plate.right && y <= plate.bottom + castSlotPx(plate.kind, plate.cast !== null) + 1 && y >= plate.bottom - plate.height);
        return under?.actor ?? null;
      },
    };
  };
}

const manaOf = ({ stage, dead }: PlacedUnit, t: number) => (dead || !stage.mana ? null : powerOn(stage.mana, t));

/** The icons of players show their spec, their figures do not. */
const showsSpec = ({ stage: { unit }, body }: PlacedUnit) => unit.kind === 'player' && unit.specIcon !== null && body !== null;

function plateOf({ t, view, layers, selected, highlight }: StageFrame, unit: PlacedUnit): Plate | null {
  const { actor, kind } = unit.stage.unit;
  if (kind === 'pet' || unit.sx < 0 || unit.sx > view.w || unit.sy < 0 || unit.sy > view.h) return null;
  const { width, height } = BAR[kind];
  const x = Math.round(unit.sx);
  return {
    unit,
    actor,
    kind,
    x,
    left: x - width / 2 - (showsSpec(unit) ? SPEC_GAP_PX + SPEC_PX : 0),
    right: x + width / 2,
    bottom: Math.round(unit.sy) - (unit.body ? 0 : UNIT_PX[kind] / 2) - ICON_GAP_PX - castSlotPx(kind, layers.casts),
    height: height + (manaOf(unit, t) ? MANA_GAP_PX + MANA_PX : 0) + (kind === 'add' ? 0 : NAME_PX),
    rank: actor === selected ? 3 : highlight?.has(actor) ? 2 : kind === 'boss' ? 1 : kind === 'player' ? 0 : -1,
    cast: layers.casts && !unit.dead && !unit.body?.fallen ? plateCastAt(unit.stage.casts, t) : null,
  };
}

function drawPlate(ctx: CanvasRenderingContext2D, frame: StageFrame, plate: Plate, shortened: Map<string, string>) {
  const { unit, actor, kind, x, bottom } = plate;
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
  if (plate.cast) drawCast(ctx, frame, plate, plate.cast, shortened);
  const withSpec = showsSpec(unit);
  if (withSpec) drawSpec(ctx, frame, unit, left - SPEC_GAP_PX - SPEC_PX, top - NAME_PX);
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
      outlined(ctx, colors, name, withSpec ? left : x, baseline, withSpec ? 'left' : 'center');
      const nameWidth = ctx.measureText(name).width;
      if (stage.healer) drawCross(ctx, colors, withSpec ? left + nameWidth + CROSS_GAP_PX : x - nameWidth / 2 - CROSS_GAP_PX, baseline - CROSS_PX);
    }
  }
  ctx.restore();
}

function drawCast(ctx: CanvasRenderingContext2D, { colors, image, index, t }: StageFrame, { kind, left, right, bottom }: Plate, { cast, state, progress }: PlateCast, shortened: Map<string, string>) {
  const height = BAR[kind].cast;
  const top = bottom + CAST_GAP_PX;
  const icon = image(spellIcon(cast.spellId));
  ctx.fillStyle = colors.plot;
  ctx.fillRect(left - 1, top - 1, height + 2, height + 2);
  if (icon) drawImageCover(ctx, icon, left + height / 2, top + height / 2, height / 2);

  const barLeft = left + height + CAST_ICON_GAP_PX;
  const width = right - barLeft;
  const fontPx = kind === 'boss' ? 11 : 10;
  const baseline = top + (height + fontPx) / 2 - 1.5;
  const textLeft = barLeft + CAST_TEXT_PAD_PX;
  const name = spellName(index, cast.spellId);
  ctx.font = stageFont(600, fontPx, colors.fontText);
  ctx.textBaseline = 'alphabetic';
  ctx.lineJoin = 'round';
  if (state === 'instant') {
    outlined(ctx, colors, shortName(ctx, name, Math.max(width, INSTANT_NAME_MIN_PX), shortened), textLeft, baseline, 'left');
    return;
  }

  drawBar(ctx, colors, barLeft, top, width, height, progress, state === 'interrupted' ? colors.bossHealth : colors.castFill);
  const time = kind === 'boss' && state === 'running' ? formatSeconds(cast.endMs - t) : null;
  const short = shortName(ctx, name, width - 2 * CAST_TEXT_PAD_PX - (time === null ? 0 : CAST_TIME_PX), shortened);
  const filled = Math.round(width * progress);
  const parts = [
    { from: barLeft, partWidth: filled, color: colors.castFillText },
    { from: barLeft + filled, partWidth: width - filled, color: colors.text },
  ];
  for (const { from, partWidth, color } of parts) {
    if (partWidth <= 0) continue;
    ctx.save();
    ctx.beginPath();
    ctx.rect(from, top, partWidth, height);
    ctx.clip();
    ctx.fillStyle = color;
    ctx.textAlign = 'left';
    ctx.fillText(short, textLeft, baseline);
    if (time !== null) {
      ctx.textAlign = 'right';
      ctx.fillText(time, right - CAST_TEXT_PAD_PX, baseline);
    }
    ctx.restore();
  }
}

function drawSpec(ctx: CanvasRenderingContext2D, { colors, image }: StageFrame, { stage, dead }: PlacedUnit, x: number, y: number) {
  const half = SPEC_PX / 2;
  const loaded = stage.icon && image(stage.icon);
  ctx.fillStyle = colors.plot;
  ctx.fillRect(x - 1, y - 1, SPEC_PX + 2, SPEC_PX + 2);
  if (loaded) {
    ctx.save();
    if (dead) ctx.filter = 'grayscale(1)';
    drawImageCover(ctx, loaded, x + half, y + half, half);
    ctx.restore();
  } else {
    ctx.fillStyle = dead ? colors.dead : unitColor(stage, colors);
    ctx.fillRect(x, y, SPEC_PX, SPEC_PX);
  }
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
  const key = `${ctx.font}|${maxPx}|${name}`;
  const known = shortened.get(key);
  if (known !== undefined) return known;
  const letters = [...name];
  let short = name;
  while (letters.length > 1 && ctx.measureText(short).width > maxPx) {
    letters.pop();
    short = `${letters.join('').trimEnd()}…`;
  }
  shortened.set(key, short);
  return short;
}
