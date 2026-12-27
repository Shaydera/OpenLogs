import type { EffectInstance, MapArtTable, RaidMapTable, ReplayCast, ReplayData, ReplayDeath, ReplayHealthTrack, ReplayPowerTrack, ReplayRaidMarker, ReplayTrack, ReplayUnit, ReplayWorldMarker } from '../../api/types';
import { formatFixed, formatPercent, formatSpan, formatYards } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { type IconRef, bossIcon, classIcon, specIcon } from '../../icons';
import { bossMonogram, initials } from '../../monogram';
import type { ReplayFilters, ReplayLayers } from '../../store';
import type { Bounds } from './camera';
import type { EffectState } from './effects';
import { type StageMap, stageMap } from './mapArt';
import { type Placement, UNKNOWN_MAP, deathAt, floorAt, goneAfterMs, groupBy, healthAt, placementAt } from './playback';
import { type StageColors, stageFont } from './stageColors';
import { type ScreenBox, type ScreenPoint, type StageSpot, type StageView, tracePolygon } from './stageView';
import { type MarkerLook, RAID_TARGET_MARKERS, WORLD_MARKERS, traceSymbol } from './worldMarkers';

export const STAGE_PAD_PX = 40;
/** The HUD captions along the stage top: 14 px in from the edge, 24 px high (the `.hud-toggle` of `.hud-meter` and `.hud-bosses`). */
export const HUD_CAPTION_ROW_PX = 14 + 24;
const HIT_PX = 14;
const MANA = 0;
export const UNIT_PX: Record<ReplayUnit['kind'], number> = { player: 22, pet: 16, boss: 28, add: 22 };
const WORLD_MARKER_PX = 26;
const EFFECT_FILL_ALPHA = 0.1;
const EFFECT_RING_GAP_PX = 4;
/** Around the feet of a figure. */
const EFFECT_RING_GAP_YD = 0.4;
const MAX_EFFECT_RINGS = 3;
const EFFECT_LABEL_PX = 12;
const EFFECT_LABEL_GAP_PX = 6;
const EFFECT_LABEL_PAD_PX = 4;
const KIND_FILTER: Record<ReplayUnit['kind'], keyof Omit<ReplayFilters, 'hidden'>> = { player: 'players', pet: 'pets', boss: 'bosses', add: 'adds' };

export interface StageUnit {
  unit: ReplayUnit;
  track: ReplayTrack;
  /** Sorted by `t`. */
  deaths: ReplayDeath[];
  raidMarkers: ReplayRaidMarker[];
  health: ReplayHealthTrack | undefined;
  mana: ReplayPowerTrack | undefined;
  casts: ReplayCast[];
  healer: boolean;
  goneAfterMs: number;
  /** Lower-case class token of a player or a pet's owner. */
  classKey: string | null;
  label: string;
  icon: IconRef | null;
  monogram: string;
}

export interface StageIndex {
  units: StageUnit[];
  byActor: Map<number, StageUnit>;
  worldMarkers: ReplayWorldMarker[];
  bounds: Bounds | null;
  stageMap: StageMap;
  spells: ReplayData['spells'];
}

export interface PlacedUnit {
  stage: StageUnit;
  x: number;
  y: number;
  sx: number;
  sy: number;
  depth: number;
  foot: StageSpot['foot'];
  body: StageSpot['body'];
  facing: number;
  stale: boolean;
  dead: boolean;
}

/** A unit and where it is in the world. */
export interface ShownUnit {
  stage: StageUnit;
  at: NonNullable<Placement>;
}

/** All logged positions of the pull, `null` without any. */
export function stageBounds(data: ReplayData): Bounds | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const track of data.tracks) {
    for (const x of track.x) {
      minX = Math.min(minX, x);
      maxX = Math.max(maxX, x);
    }
    for (const y of track.y) {
      minY = Math.min(minY, y);
      maxY = Math.max(maxY, y);
    }
  }
  return minX <= maxX ? { minX, minY, maxX, maxY } : null;
}

function unitIcon(unit: ReplayUnit, encounterId: number): IconRef | null {
  if (unit.kind === 'boss') return encounterId > 0 ? bossIcon(encounterId) : null;
  if (unit.specIcon !== null) return specIcon(unit.specIcon);
  if (unit.classId !== null && unit.kind === 'player') return classIcon(unit.classId);
  return null;
}

const byActorOf = (units: StageUnit[]) => new Map(units.map((stage) => [stage.unit.actor, stage]));

/** The bundle's per-unit lookups and its floor, built once so the stage does not scan the whole bundle every frame. */
export function indexStage(data: ReplayData, mapArt: MapArtTable | null, raidMaps: RaidMapTable | null = null): StageIndex {
  const tracks = new Map(data.tracks.map((track) => [track.actor, track]));
  const health = new Map(data.health.map((track) => [track.actor, track]));
  const mana = new Map(data.power.filter(({ powerType }) => powerType === MANA).map((track) => [track.actor, track]));
  const healers = new Set(data.roster.filter(({ role }) => role === 'healer').map(({ actorId }) => actorId));
  const deaths = groupBy(data.deaths, (death) => death.actor);
  const raidMarkers = groupBy(data.raidMarkers, (marker) => marker.actor);
  const casts = groupBy(data.casts, (cast) => cast.caster);
  const classTokens = new Map(data.roster.map((player) => [player.actorId, player.classToken?.toLowerCase() ?? null]));
  const units: StageUnit[] = [];
  for (const unit of data.units) {
    const track = tracks.get(unit.actor);
    if (!track) continue;
    units.push({
      unit,
      track,
      deaths: [...(deaths.get(unit.actor) ?? [])].sort((a, b) => a.t - b.t),
      raidMarkers: raidMarkers.get(unit.actor) ?? [],
      health: health.get(unit.actor),
      mana: mana.get(unit.actor),
      casts: casts.get(unit.actor) ?? [],
      healer: healers.has(unit.actor),
      goneAfterMs: goneAfterMs(unit.kind, track, health.get(unit.actor)),
      classKey: classTokens.get(unit.kind === 'pet' ? (unit.owner ?? -1) : unit.actor) ?? null,
      label: unit.name,
      icon: unitIcon(unit, data.encounterId),
      monogram: unit.kind === 'boss' ? bossMonogram(unit.name) : unit.kind === 'player' ? unit.name.slice(0, 2) : initials(unit.name).toUpperCase(),
    });
  }
  return {
    units,
    byActor: byActorOf(units),
    worldMarkers: data.worldMarkers,
    bounds: stageBounds(data),
    stageMap: stageMap(data, mapArt, raidMaps),
    spells: data.spells,
  };
}

/** Where `stage` is at `t`, with the death that may hold it in place; `null` before its first sample and once it is gone. */
export function placeUnit(stage: StageUnit, t: number) {
  return t > stage.goneAfterMs ? null : placementAt(stage.track, t, deathAt(stage.deaths, t));
}

/** `index` for a stage that shows all floors at once. */
export const onEveryFloor = (index: StageIndex): StageIndex => ({ ...index, stageMap: { ...index.stageMap, uiMapId: null } });

export const withUnits = (index: StageIndex, units: StageUnit[]): StageIndex => ({ ...index, units, byActor: byActorOf(units) });

/** Whether `stage` is at `t` on a known floor other than the one the stage shows, and so is not drawn. */
export function onOtherFloor(index: StageIndex, stage: StageUnit, t: number): boolean {
  const shownFloor = index.stageMap.uiMapId;
  if (shownFloor === null) return false;
  const floor = floorAt(stage.track, t, deathAt(stage.deaths, t));
  return floor !== UNKNOWN_MAP && floor !== shownFloor;
}

/** `states` without the effects anchored to a unit on another floor. */
export function effectsOnStage(index: StageIndex, states: EffectState[], t: number): EffectState[] {
  return states.filter(({ effect: { anchor } }) => {
    const anchorUnit = anchor?.type === 'unit' ? index.byActor.get(anchor.actor) : undefined;
    return !anchorUnit || !onOtherFloor(index, anchorUnit, t);
  });
}

/** The units `filters` lets through that are there at `t`, on any floor. */
export function shownUnits(index: StageIndex, t: number, filters: ReplayFilters): ShownUnit[] {
  const hidden = new Set(filters.hidden);
  return index.units.flatMap((stage) => {
    const at = stage.unit.unseen || !filters[KIND_FILTER[stage.unit.kind]] || hidden.has(stage.unit.actor) ? null : placeUnit(stage, t);
    return at ? [{ stage, at }] : [];
  });
}

/** The units `filters` shows at `t` with their screen positions, and those it would show but are on another floor than the stage. */
export function placeUnits(index: StageIndex, t: number, filters: ReplayFilters, view: StageView): { placed: PlacedUnit[]; otherFloor: StageUnit[] } {
  const placed: PlacedUnit[] = [];
  const otherFloor: StageUnit[] = [];
  for (const { stage, at } of shownUnits(index, t, filters)) {
    if (onOtherFloor(index, stage, t)) {
      otherFloor.push(stage);
      continue;
    }
    const spot = view.unit(stage, at);
    if (spot) placed.push({ stage, ...at, sx: spot.x, sy: spot.y, depth: spot.depth, foot: spot.foot, body: spot.body });
  }
  return { placed, otherFloor };
}

/** The icon or player nearest to (`sx`, `sy`) within its reach, else the foremost other unit whose body is there, else `null`. A player whose body is there hides those behind. */
export function hitUnit(placed: PlacedUnit[], sx: number, sy: number): PlacedUnit | null {
  const isLarge = ({ stage, body }: PlacedUnit) => body !== null && stage.unit.kind !== 'player';
  const under = placed.flatMap((unit) => {
    const { body } = unit;
    const distance = body ? distanceToLine(sx, sy, body.from, body.to) : Math.hypot(unit.sx - sx, unit.sy - sy);
    return distance <= Math.max(HIT_PX, body?.halfWidth ?? 0) ? [{ unit, distance }] : [];
  });
  const foremost = (units: typeof under) => units.sort((a, b) => a.unit.depth - b.unit.depth)[0];
  const small = under.filter(({ unit }) => !isLarge(unit));
  const inFront = foremost(small.filter(({ unit, distance }) => unit.body !== null && distance <= unit.body.halfWidth));
  const [nearest] = small.filter((other) => !inFront || other === inFront || other.unit.body === null).sort((a, b) => a.distance - b.distance);
  return (nearest ?? foremost(under))?.unit ?? null;
}

function distanceToLine(x: number, y: number, from: { x: number; y: number }, to: { x: number; y: number }): number {
  const [dx, dy] = [to.x - from.x, to.y - from.y];
  const along = ((x - from.x) * dx + (y - from.y) * dy) / (dx * dx + dy * dy || 1);
  const share = Math.min(1, Math.max(0, along));
  return Math.hypot(x - from.x - dx * share, y - from.y - dy * share);
}

const images = new Map<string, HTMLImageElement>();
const waiting = new Map<string, Set<() => void>>();

/** The image at `src` once loaded, loading it on first use; until then `null`, and `onSettled` runs once it loads or fails. A broken image stays `null`. */
export function stageImage(src: string, onSettled: () => void): HTMLImageElement | null {
  let image = images.get(src);
  if (!image) {
    const loading = new Image();
    const settle = () => {
      waiting.get(src)?.forEach((listener) => listener());
      waiting.delete(src);
    };
    loading.addEventListener('load', settle, { once: true });
    loading.addEventListener('error', settle, { once: true });
    loading.decoding = 'async';
    loading.src = src;
    images.set(src, loading);
    image = loading;
  }
  if (!image.complete) {
    const listeners = waiting.get(src) ?? new Set();
    listeners.add(onSettled);
    waiting.set(src, listeners);
    return null;
  }
  return image.naturalWidth > 0 ? image : null;
}

/** Whether the image at `src` was asked for through `stageImage` and failed to load. */
export function stageImageFailed(src: string): boolean {
  const image = images.get(src);
  return image !== undefined && image.complete && image.naturalWidth === 0;
}

/** Draws a nameplate above each of `units`. `hit` finds the unit of the plate at a point. */
export type DrawPlates = (ctx: CanvasRenderingContext2D, frame: StageFrame, units: PlacedUnit[]) => DrawnPlates;
export interface DrawnPlates {
  hit(at: { x: number; y: number }): number | null;
}

export interface StageFrame {
  view: StageView;
  t: number;
  colors: StageColors;
  index: StageIndex;
  placed: PlacedUnit[];
  layers: ReplayLayers;
  selected: number | null;
  highlight: ReadonlySet<number> | null;
  hover: PlacedUnit | null;
  /** The effects up at `t`; empty while the effects layer is off. */
  effects: EffectState[];
  /** The effect picked in the effect list, drawn with a thicker outline. */
  selectedEffect: EffectInstance | null;
  /** The loaded image of an icon ref, else `null`. */
  image: (icon: IconRef) => HTMLImageElement | null;
  /** Takes the place of the names under the icons. */
  drawPlates: DrawPlates | null;
}

function drawSymbol(ctx: CanvasRenderingContext2D, look: MarkerLook, colors: StageColors, cx: number, cy: number, size: number) {
  ctx.fillStyle = colors.markers[look.symbol];
  traceSymbol(ctx, look.symbol, cx, cy, size);
  ctx.fill();
}

function drawWorldMarkers(ctx: CanvasRenderingContext2D, { view, t: now, colors, index }: StageFrame) {
  const r = WORLD_MARKER_PX / 2;
  for (const marker of index.worldMarkers) {
    const look = WORLD_MARKERS[marker.marker];
    if (!look || now < marker.startMs || now >= marker.endMs) continue;
    const spot = view.spot(marker.x, marker.y);
    if (!spot) continue;
    ctx.save();
    ctx.beginPath();
    ctx.arc(spot.x, spot.y, r, 0, 2 * Math.PI);
    ctx.globalAlpha = 0.1;
    ctx.fillStyle = colors.text;
    ctx.fill();
    ctx.globalAlpha = 0.22;
    ctx.strokeStyle = colors.text;
    ctx.lineWidth = 1;
    ctx.stroke();
    ctx.globalAlpha = 1;
    drawSymbol(ctx, look, colors, spot.x, spot.y, 16);
    ctx.restore();
  }
}

function effectLabel(effect: EffectInstance): string {
  const values = { name: effect.name, radius: formatYards(effect.radiusYd) };
  return effect.estimated ? t('replay.effectAreaEstimated', values) : t('replay.effectArea', values);
}

/** Where the label of a circle inside `box` goes: centred above it, but kept on the stage below the HUD captions while any of the circle is. */
export function effectLabelAt(box: ScreenBox, labelW: number, w: number, h: number): [x: number, bottom: number] {
  const middle = (box.left + box.right) / 2;
  const above = box.top - EFFECT_LABEL_GAP_PX;
  const onStage = box.right >= 0 && box.left <= w && box.bottom >= 0 && box.top <= h;
  if (!onStage) return [middle, above];
  const half = labelW / 2 + EFFECT_LABEL_PAD_PX;
  const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), Math.max(min, max));
  return [clamp(middle, half, w - half), clamp(above, HUD_CAPTION_ROW_PX + EFFECT_LABEL_PAD_PX + EFFECT_LABEL_PX, h - EFFECT_LABEL_PAD_PX)];
}

/** A circle in the effect's colour with its name and radius above. */
function drawEffectArea(ctx: CanvasRenderingContext2D, frame: StageFrame, state: EffectState) {
  const { effect, center } = state;
  if (!center) return;
  const { colors, view } = frame;
  const around = effect.anchor?.type === 'unit' ? frame.index.byActor.get(effect.anchor.actor) : undefined;
  const circle = view.circle(center.x, center.y, effect.radiusYd, around);
  if (!circle) return;
  const color = colors.effects[effect.category];
  ctx.save();
  ctx.globalAlpha = center.stale ? 0.5 : 1;
  ctx.beginPath();
  circle.trace(ctx);
  ctx.save();
  ctx.globalAlpha *= EFFECT_FILL_ALPHA;
  ctx.fillStyle = color;
  ctx.fill();
  ctx.restore();
  ctx.setLineDash(effect.estimated ? [6, 4] : []);
  ctx.strokeStyle = color;
  ctx.lineWidth = effect === frame.selectedEffect ? 4 : 2;
  ctx.stroke();
  ctx.setLineDash([]);
  const label = effectLabel(effect);
  ctx.font = stageFont(600, EFFECT_LABEL_PX, colors.fontText);
  const [labelX, labelY] = effectLabelAt(circle, ctx.measureText(label).width, view.w, view.h);
  ctx.textAlign = 'center';
  ctx.textBaseline = 'bottom';
  ctx.lineJoin = 'round';
  ctx.lineWidth = 3;
  ctx.strokeStyle = colors.plot;
  ctx.strokeText(label, labelX, labelY);
  ctx.fillStyle = color;
  ctx.fillText(label, labelX, labelY);
  ctx.restore();
}

/**
 * Rings around the players of each drawn effect: solid in its colour where the log shows it reached them, dashed where it
 * is missing. The effect picked in the list gets the innermost, thicker rings and the others' rings fade.
 */
function drawEffectRings(ctx: CanvasRenderingContext2D, frame: StageFrame, units: PlacedUnit[], drawn: EffectState[]) {
  const { view, colors, selected, highlight, selectedEffect } = frame;
  const byActor = new Map(units.map((unit) => [unit.stage.unit.actor, unit]));
  const ringCount = new Map<number, number>();
  const anyPicked = drawn.some((state) => state.effect === selectedEffect);
  const ring = (actor: number, color: string, dashed: boolean, picked: boolean) => {
    const unit = byActor.get(actor);
    const slot = ringCount.get(actor) ?? 0;
    if (!unit || slot >= MAX_EFFECT_RINGS) return;
    ringCount.set(actor, slot + 1);
    const emphasized = actor === selected || (highlight?.has(actor) ?? false);
    const r = UNIT_PX[unit.stage.unit.kind] / 2 + (emphasized ? 10 : 4) + slot * EFFECT_RING_GAP_PX;
    ctx.save();
    ctx.globalAlpha = (unit.stale ? 0.5 : 1) * (highlight && !emphasized ? 0.35 : 1) * (anyPicked && !picked ? 0.35 : 1);
    ctx.beginPath();
    if (unit.body) {
      const { ringYd, pxPerYard } = unit.body;
      const gapYd = Math.max(EFFECT_RING_GAP_YD, EFFECT_RING_GAP_PX / pxPerYard);
      view.circle(unit.x, unit.y, ringYd + (slot + 1) * gapYd, unit.stage)?.trace(ctx);
    } else ctx.arc(unit.sx, unit.sy, r, 0, 2 * Math.PI);
    ctx.setLineDash(dashed ? [4, 3] : []);
    ctx.strokeStyle = color;
    ctx.lineWidth = picked ? 3 : 2;
    ctx.stroke();
    ctx.restore();
  };
  const pickedFirst = [...drawn].sort((a, b) => Number(b.effect === selectedEffect) - Number(a.effect === selectedEffect));
  for (const state of pickedFirst) {
    const picked = state.effect === selectedEffect;
    for (const actor of state.affected) ring(actor, colors.effects[state.effect.category], false, picked);
    for (const actor of state.missing) ring(actor, colors.effectMissing, true, picked);
  }
}

export function unitColor(stage: StageUnit, colors: StageColors): string {
  if (stage.unit.kind === 'boss') return colors.boss;
  if (stage.unit.kind === 'add') return colors.add;
  return (stage.classKey && colors.classes[stage.classKey]) || colors.text;
}

function labelColor(unit: PlacedUnit, colors: StageColors): string {
  if (unit.dead) return colors.muted;
  return unit.stage.classKey ? unitColor(unit.stage, colors) : colors.text;
}

function traceShape(ctx: CanvasRenderingContext2D, kind: ReplayUnit['kind'], sx: number, sy: number, half: number) {
  ctx.beginPath();
  if (kind === 'player' || kind === 'pet') ctx.arc(sx, sy, half, 0, 2 * Math.PI);
  else ctx.roundRect(sx - half, sy - half, half * 2, half * 2, kind === 'boss' ? 5 : 3);
}

export function drawImageCover(ctx: CanvasRenderingContext2D, image: HTMLImageElement, sx: number, sy: number, half: number) {
  const side = Math.min(image.naturalWidth, image.naturalHeight);
  ctx.drawImage(image, (image.naturalWidth - side) / 2, (image.naturalHeight - side) / 2, side, side, sx - half, sy - half, half * 2, half * 2);
}

function activeRaidMarker(stage: StageUnit, now: number): MarkerLook | null {
  const marker = stage.raidMarkers.find((m) => m.startMs <= now && now < m.endMs);
  return marker ? (RAID_TARGET_MARKERS[marker.marker] ?? null) : null;
}

function drawUnit(ctx: CanvasRenderingContext2D, frame: StageFrame, unit: PlacedUnit) {
  const { colors, selected, highlight } = frame;
  const { stage, sx, sy } = unit;
  const { kind } = stage.unit;
  const half = UNIT_PX[kind] / 2;
  const isSelected = stage.unit.actor === selected;
  const highlighted = highlight?.has(stage.unit.actor) ?? false;
  const fill = unit.dead ? colors.dead : unitColor(stage, colors);

  ctx.save();
  ctx.globalAlpha = (unit.stale ? 0.5 : 1) * (highlight && !highlighted && !isSelected ? 0.35 : 1);

  if (unit.foot) {
    ctx.beginPath();
    unit.foot.ring?.trace(ctx);
    if (!unit.body) {
      ctx.moveTo(sx, sy);
      ctx.lineTo(unit.foot.x, unit.foot.y);
    }
    ctx.strokeStyle = isSelected ? colors.accent : unit.body && highlighted ? colors.text : fill;
    ctx.lineWidth = unit.body && isSelected ? 4 : 2;
    ctx.stroke();
  }
  if (!unit.body) drawIcon(ctx, frame, unit, fill);
  else if (unit.body.arrow && showsFacing(frame, unit)) fillArrow(ctx, unit.body.arrow, colors);
  const raidMarker = activeRaidMarker(stage, frame.t);
  if (raidMarker) {
    const mx = unit.body ? sx : sx + half * 0.8;
    const my = unit.body ? sy : sy - half * 0.8;
    ctx.beginPath();
    ctx.arc(mx, my, 6.5, 0, 2 * Math.PI);
    ctx.fillStyle = colors.plot;
    ctx.fill();
    drawSymbol(ctx, raidMarker, colors, mx, my, 11);
  }
  ctx.restore();
}

function drawIcon(ctx: CanvasRenderingContext2D, frame: StageFrame, unit: PlacedUnit, fill: string) {
  const { view, colors, selected, highlight } = frame;
  const { stage, sx, sy } = unit;
  const { kind } = stage.unit;
  const half = UNIT_PX[kind] / 2;
  const isSelected = stage.unit.actor === selected;
  const highlighted = highlight?.has(stage.unit.actor) ?? false;
  if (isSelected || highlighted) {
    ctx.beginPath();
    ctx.arc(sx, sy, half + 4, 0, 2 * Math.PI);
    ctx.strokeStyle = isSelected ? colors.accent : colors.text;
    ctx.lineWidth = 2;
    ctx.stroke();
  }
  if (isSelected) {
    ctx.save();
    ctx.globalAlpha *= 0.33;
    ctx.beginPath();
    ctx.arc(sx, sy, half + 6.5, 0, 2 * Math.PI);
    ctx.strokeStyle = colors.accent;
    ctx.lineWidth = 3;
    ctx.stroke();
    ctx.restore();
  }

  const image = stage.icon ? frame.image(stage.icon) : null;
  traceShape(ctx, kind, sx, sy, half);
  if (image) {
    ctx.save();
    ctx.clip();
    if (unit.dead) ctx.filter = 'grayscale(1)';
    drawImageCover(ctx, image, sx, sy, half);
    ctx.restore();
  } else {
    ctx.fillStyle = fill;
    ctx.fill();
    if (kind !== 'pet') {
      ctx.fillStyle = colors.plot;
      ctx.font = stageFont(700, kind === 'boss' ? 11 : 10, colors.fontLabel);
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(stage.monogram, sx, sy + 0.5);
    }
  }
  const round = kind === 'player' || kind === 'pet';
  traceShape(ctx, kind, sx, sy, round ? half - 1 : half);
  ctx.strokeStyle = round ? fill : colors.iconRing;
  ctx.lineWidth = round ? 2 : 1;
  ctx.stroke();

  if (showsFacing(frame, unit)) {
    const [dx, dy] = view.facing(stage, unit);
    const base = half + 2;
    const tip = half + 7;
    const arrow: ScreenPoint[] = [
      [sx + dx * tip, sy + dy * tip],
      [sx + dx * base - dy * 3.5, sy + dy * base + dx * 3.5],
      [sx + dx * base + dy * 3.5, sy + dy * base - dx * 3.5],
    ];
    fillArrow(ctx, arrow, colors);
  }
}

const showsFacing = ({ layers }: StageFrame, unit: PlacedUnit) => layers.facing && !unit.dead;

function fillArrow(ctx: CanvasRenderingContext2D, corners: ScreenPoint[], colors: StageColors) {
  ctx.beginPath();
  tracePolygon(ctx, corners);
  ctx.fillStyle = colors.text;
  ctx.fill();
}

function drawName(ctx: CanvasRenderingContext2D, frame: StageFrame, unit: PlacedUnit) {
  const { colors } = frame;
  const isSelected = unit.stage.unit.actor === frame.selected;
  const top = unit.sy + UNIT_PX[unit.stage.unit.kind] / 2 + (isSelected ? 9 : 3);
  ctx.save();
  ctx.globalAlpha = unit.stale ? 0.6 : 1;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'top';
  if (isSelected) {
    ctx.font = stageFont(600, 12, colors.fontText);
    const width = ctx.measureText(unit.stage.label).width + 12;
    ctx.beginPath();
    ctx.roundRect(unit.sx - width / 2, top - 1, width, 18, 4);
    ctx.fillStyle = colors.panelRaised;
    ctx.fill();
    ctx.strokeStyle = colors.line;
    ctx.lineWidth = 1;
    ctx.stroke();
    ctx.fillStyle = labelColor(unit, colors);
    ctx.fillText(unit.stage.label, unit.sx, top + 2);
  } else {
    ctx.font = stageFont(500, 11, colors.fontText);
    ctx.lineJoin = 'round';
    ctx.lineWidth = 3;
    ctx.strokeStyle = colors.plot;
    ctx.strokeText(unit.stage.label, unit.sx, top);
    ctx.fillStyle = labelColor(unit, colors);
    ctx.fillText(unit.stage.label, unit.sx, top);
  }
  ctx.restore();
}

type TipLine = { text: string; color: string };

function missingLine(effect: EffectInstance): string {
  return effect.category === 'heal' ? t('replay.effectNoHeal', { name: effect.name, window: formatSpan(effect.tickWindowMs) }) : t('replay.effectNotLogged', { name: effect.name });
}

function tooltipLines(frame: StageFrame, unit: PlacedUnit): TipLine[] {
  const facts: string[] = [];
  const health = unit.stage.health && healthAt(unit.stage.health, frame.t);
  if (health && health.max > 0) facts.push(t('replay.tipHealth', { value: formatPercent((health.current / health.max) * 100) }));
  const selected = frame.selected === null ? undefined : frame.index.byActor.get(frame.selected);
  if (selected && selected !== unit.stage && !onOtherFloor(frame.index, selected, frame.t)) {
    const at = placeUnit(selected, frame.t);
    if (at) facts.push(t('replay.tipDistance', { distance: formatFixed(Math.hypot(unit.x - at.x, unit.y - at.y), 1), name: selected.label }));
  }
  const lines = facts.length > 0 ? [{ text: facts.join(' · '), color: frame.colors.muted }] : [];
  for (const state of frame.effects) {
    if (state.center && state.missing.includes(unit.stage.unit.actor)) lines.push({ text: missingLine(state.effect), color: frame.colors.effectMissing });
  }
  return lines;
}

function drawTooltip(ctx: CanvasRenderingContext2D, frame: StageFrame, unit: PlacedUnit) {
  const { colors } = frame;
  const { w, h } = frame.view;
  const lines = tooltipLines(frame, unit);
  ctx.save();
  ctx.font = stageFont(600, 13, colors.fontText);
  let width = ctx.measureText(unit.stage.label).width;
  ctx.font = stageFont(400, 12, colors.fontText);
  for (const line of lines) width = Math.max(width, ctx.measureText(line.text).width);
  const boxW = width + 20;
  const boxH = 16 + 17 * (1 + lines.length);
  const left = Math.max(4, Math.min(unit.sx + 16, w - boxW - 4));
  const top = unit.sy + 18 + boxH > h - 4 ? Math.max(4, unit.sy - 18 - boxH) : unit.sy + 18;
  ctx.beginPath();
  ctx.roundRect(left + 0.5, top + 0.5, boxW, boxH, 8);
  ctx.fillStyle = colors.panelRaised;
  ctx.fill();
  ctx.strokeStyle = colors.line;
  ctx.lineWidth = 1;
  ctx.stroke();
  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.font = stageFont(600, 13, colors.fontText);
  ctx.fillStyle = labelColor(unit, colors);
  ctx.fillText(unit.stage.label, left + 10, top + 8);
  ctx.font = stageFont(400, 12, colors.fontText);
  lines.forEach((line, i) => {
    ctx.fillStyle = line.color;
    ctx.fillText(line.text, left + 10, top + 8 + 17 * (i + 1));
  });
  ctx.restore();
}

/**
 * What stands on the ground in one frame: world markers, effect areas, units with their markers, effect rings, names, the
 * hover tooltip. Returns the nameplates it drew in place of the names, if any.
 */
export function drawStage(ctx: CanvasRenderingContext2D, frame: StageFrame): DrawnPlates | null {
  if (frame.layers.worldMarkers) drawWorldMarkers(ctx, frame);
  const drawn = frame.effects.filter((state) => state.center !== null);
  const picked = (state: EffectState) => (state.effect === frame.selectedEffect ? 1 : 0);
  for (const state of [...drawn].sort((a, b) => picked(a) - picked(b))) drawEffectArea(ctx, frame, state);
  const rank = (unit: PlacedUnit) => {
    const actor = unit.stage.unit.actor;
    if (actor === frame.selected) return 3;
    if (frame.highlight?.has(actor)) return 2;
    return frame.highlight ? 0 : 1;
  };
  const ordered = [...frame.placed].sort((a, b) => rank(a) - rank(b) || b.depth - a.depth);
  for (const unit of ordered) drawUnit(ctx, frame, unit);
  drawEffectRings(ctx, frame, ordered, drawn);
  const named = ordered.filter((unit) => frame.layers.names || unit.stage.unit.actor === frame.selected);
  const plates = frame.drawPlates?.(ctx, frame, named) ?? null;
  const isSelectedPet = ({ stage: { unit } }: PlacedUnit) => unit.kind === 'pet' && unit.actor === frame.selected;
  // Pets get no nameplate, but the selected unit always shows its name.
  for (const unit of plates ? named.filter(isSelectedPet) : named) drawName(ctx, frame, unit);
  if (frame.hover) drawTooltip(ctx, frame, frame.hover);
  return plates;
}
