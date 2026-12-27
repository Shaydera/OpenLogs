import type { RaidRoom, ReplayTrack, ReplayUnit } from '../../../api/types';
import { type Bounds, pinchOf } from '../camera';
import { deathAt, isDeadAt } from '../playback';
import type { StageCamera, ViewOptions } from '../stageCamera';
import type { ShownUnit, StageIndex, StageUnit } from '../stageDraw';
import { type ScreenPoint, type StageCircle, type StageView, circleThrough } from '../stageView';
import type { FloorMap } from './floorMap';
import { bossPlateRoomPx } from './nameplates';
import { type Orbit, type RoomPoint, moved, openingOrbit, projector, pxPerYard, turned, zoomed } from './orbit';
import { type Standing, standing } from './standing';

/** Anything closer than this to the viewer counts as behind. */
const NEAR_YD = 1;
/** How far the icons float above the floor. */
const ICON_HEIGHT_YD: Record<ReplayUnit['kind'], number> = { player: 4, boss: 5.1, add: 4.8, pet: 2.4 };
export const FOOT_RING_YD = 1;
/** The name of a boss taller than this would often be off the screen. */
const MAX_NAME_HEIGHT_YD = 15;
const NAME_HEIGHT_STEPS = 16;
/** The corners of a figure's facing arrow in arrow lengths, tip first: how far in front of its ring and to its left. */
const ARROW: [ahead: number, left: number][] = [
  [1.3, 0],
  [0.3, 0.6],
  [0.3, -0.6],
];
/** An arrow is this long, but not too small to see from afar. */
const ARROW_YD = 0.4;
const ARROW_PX = 7;
const CIRCLE_CORNERS = 48;
/** A circle follows the floor up and down by this much; further away is a wall or a hole. */
const CIRCLE_FOLLOWS_YD = 4;
const RADIANS_PER_PX = 0.005;
const RADIANS_PER_STEP = 0.12;

/** The size of a unit that is shown as a model. */
export interface Body {
  heightYd: number;
  halfWidthYd: number;
  /** The radius of the ring around its feet. */
  ringYd: number;
  /** Once it has fallen: the line through its body, x where it looked and y to its left. */
  lying: { from: readonly [number, number]; to: readonly [number, number]; halfWidthYd: number } | null;
  /** Which way it is turned, like a logged facing. */
  headingAt(t: number): number;
  /** Whether it falls over once a kill has ended. */
  fallsAfterKill: boolean;
}
type BodyOf = (actor: number) => Body | null;

export interface RoomCamera extends StageCamera {
  readonly orbit: Orbit;
  readonly level: number;
  /** Where in the room a unit stands that is at a world point. */
  placeOf(unit: ShownUnit, now: number): RoomPoint;
}

/** This share of the players' positions at each edge does not widen the opening view. */
const STRAY_SHARE = 0.05;

/** The part of the world the players spent the fight in; `null` without a logged position. */
function foughtIn(tracks: ReplayTrack[]): Bounds | null {
  const spread = (values: number[]) => {
    values.sort((a, b) => a - b);
    const strays = Math.floor(values.length * STRAY_SHARE);
    return [values[strays], values[values.length - 1 - strays]];
  };
  const [minX, maxX] = spread(tracks.flatMap(({ x }) => x));
  const [minY, maxY] = spread(tracks.flatMap(({ y }) => y));
  return minX === undefined ? null : { minX, maxX, minY, maxY };
}

/** The camera in a boss room. It opens on where the players fought. */
export function roomCamera(room: RaidRoom, index: StageIndex, floor: FloorMap, bodyOf: BodyOf = () => null): RoomCamera {
  const players = index.units.filter(({ unit }) => unit.kind === 'player').map(({ track }) => track);
  const stand = standing(index.units.map(({ track }) => track), room, floor, new Set(players.map(({ actor }) => actor)));
  const frame = foughtIn(players);
  let orbit: Orbit | null = null;
  let userMoved = false;
  let w = 0;
  let h = 0;

  const current = (): Orbit => (orbit ??= openingOrbit(frame, room, stand.level, w > 0 && h > 0 ? w / h : Infinity));
  const move = (next: Orbit) => {
    orbit = next;
    userMoved = true;
  };

  return {
    drags: { main: 'turns', secondary: 'moves' },
    level: stand.level,
    get orbit() {
      return current();
    },
    resize(width, height) {
      w = width;
      h = height;
      if (!userMoved) orbit = null;
    },
    fit() {
      orbit = null;
      userMoved = false;
    },
    centre(stage, at, now) {
      orbit = { ...current(), target: placeIn(room, stand, stage, at, now) };
    },
    drag(from, button) {
      const origin = current();
      if (button === 'secondary') {
        return (to) => {
          move(moved(origin, room.radius, w, h, from, to));
        };
      }
      return (to) => {
        const { turn, tilt } = turned(origin, (to.x - from.x) * RADIANS_PER_PX, (to.y - from.y) * RADIANS_PER_PX);
        move({ ...current(), turn, tilt });
      };
    },
    pinch(from) {
      const origin = current();
      return (to) => {
        const { factor, start, end } = pinchOf(from, to);
        move(moved(zoomed(origin, room.radius, factor, w, h, start), room.radius, w, h, start, end));
      };
    },
    zoom(factor, at) {
      const before = current();
      const next = zoomed(before, room.radius, factor, w, h, at);
      if (next.distance === before.distance) return false;
      move(next);
      return true;
    },
    turn(right, up) {
      move(turned(current(), right * RADIANS_PER_STEP, up * RADIANS_PER_STEP));
      return true;
    },
    placeOf: ({ stage, at }, now) => placeIn(room, stand, stage, at, now),
    view: (now, options = { killIsOver: false, casts: false }) => roomView(room, floor, stand, bodyOf, current(), w, h, now, options),
  };
}

/** A dead unit lies where it died, whatever its track says afterwards. */
function heightOf(stand: Standing, { unit, deaths }: StageUnit, at: { x: number; y: number }, now: number): number {
  const death = deathAt(deaths, now);
  return stand.heightOf(unit.actor, isDeadAt(death, now) ? death.t : now, at.x, at.y);
}

function placeIn({ centre }: RaidRoom, stand: Standing, stage: StageUnit, at: { x: number; y: number }, now: number): RoomPoint {
  return [at.x - centre[0], at.y - centre[1], heightOf(stand, stage, at, now)];
}

function roomView({ centre }: RaidRoom, floor: FloorMap, stand: Standing, bodyOf: BodyOf, orbit: Orbit, w: number, h: number, now: number, { killIsOver, casts }: ViewOptions): StageView {
  const plateRoomPx = bossPlateRoomPx(casts);
  const project = projector(orbit, w, h);
  const inRoom = (x: number, y: number, z: number): RoomPoint => [x - centre[0], y - centre[1], z];
  const floorAt = (x: number, y: number) => floor.heightAt(x - centre[0], y - centre[1]) ?? stand.level;

  const circleAt = (x: number, y: number, z: number, radiusYd: number): StageCircle | null => {
    const corners = Array.from({ length: CIRCLE_CORNERS }, (_, i): RoomPoint => {
      const angle = (i / CIRCLE_CORNERS) * 2 * Math.PI;
      const [cx, cy] = [x + Math.cos(angle) * radiusYd, y + Math.sin(angle) * radiusYd];
      const height = floorAt(cx, cy);
      return inRoom(cx, cy, Math.abs(height - z) <= CIRCLE_FOLLOWS_YD ? height : z);
    });
    const outline = inFront(corners, (corner) => project(corner).depth).map((corner): ScreenPoint => {
      const at = project(corner);
      return [at.x, at.y];
    });
    return outline.length < 3 ? null : circleThrough(outline);
  };

  return {
    w,
    h,
    unit(stage, at) {
      const z = heightOf(stand, stage, at, now);
      const above = (yards: number) => project(inRoom(at.x, at.y, z + yards));
      const size = bodyOf(stage.unit.actor);
      const foot = above(0);
      if (foot.depth < NEAR_YD) return null;
      const icon = above(size ? nameHeight(size, stage.unit.kind, plateRoomPx, above) : ICON_HEIGHT_YD[stage.unit.kind]);
      if (icon.depth < NEAR_YD) return null;
      const scale = pxPerYard(foot.depth, h);
      const onFloor = (angle: number, [ahead, left]: readonly [number, number]) => {
        const [north, west] = [Math.cos(angle), Math.sin(angle)];
        return project(inRoom(at.x + ahead * north - left * west, at.y + ahead * west + left * north, z));
      };
      const arrowOf = ({ ringYd }: Body): ScreenPoint[] | null => {
        const length = Math.max(ARROW_YD, ARROW_PX / scale);
        const corners = ARROW.map(([ahead, left]) => onFloor(at.facing, [ringYd + ahead * length, left * length]));
        return corners.some(({ depth }) => depth < NEAR_YD) ? null : corners.map(({ x, y }) => [x, y]);
      };
      const outlineOf = ({ lying, heightYd, halfWidthYd, headingAt, fallsAfterKill }: Body) => {
        const fallen = at.dead || (killIsOver && fallsAfterKill);
        const onGround = fallen ? lying : null;
        const [from, to] = onGround ? [onGround.from, onGround.to].map((end) => onFloor(headingAt(now), end)) : [foot, above(heightYd)];
        return { from: from.depth < NEAR_YD ? foot : from, to: to.depth < NEAR_YD ? icon : to, halfWidth: (onGround?.halfWidthYd ?? halfWidthYd) * scale, fallen };
      };
      return {
        x: icon.x,
        y: icon.y,
        depth: icon.depth,
        foot: { x: foot.x, y: foot.y, ring: circleAt(at.x, at.y, z, size?.ringYd ?? FOOT_RING_YD) },
        body: size && { ...outlineOf(size), ringYd: size.ringYd, pxPerYard: scale, arrow: arrowOf(size) },
      };
    },
    spot(x, y) {
      const at = project(inRoom(x, y, floorAt(x, y)));
      return at.depth < NEAR_YD ? null : { ...at, foot: null, body: null };
    },
    circle: (x, y, radiusYd, around) => circleAt(x, y, around ? heightOf(stand, around, { x, y }, now) : floorAt(x, y), radiusYd),
    facing(stage, { x, y, facing }) {
      const z = heightOf(stand, stage, { x, y }, now);
      const [from, to] = [project(inRoom(x, y, z)), project(inRoom(x + Math.cos(facing), y + Math.sin(facing), z))];
      const [right, down] = [to.x - from.x, to.y - from.y];
      const length = Math.hypot(right, down) || 1;
      return [right / length, down / length];
    },
  };
}

/** Above a player's head; for any other the highest point of its body whose name is not cut off by the upper edge of the stage. */
function nameHeight({ heightYd }: Body, kind: ReplayUnit['kind'], plateRoomPx: number, above: (yards: number) => { y: number; depth: number }): number {
  if (kind === 'player') return heightYd;
  const yards = Math.min(heightYd, MAX_NAME_HEIGHT_YD);
  const fits = (height: number) => {
    const { y, depth } = above(height);
    return depth >= NEAR_YD && y >= plateRoomPx;
  };
  if (fits(yards) || !fits(0)) return yards;
  let [low, high] = [0, yards];
  for (let i = 0; i < NAME_HEIGHT_STEPS; i++) {
    const middle = (low + high) / 2;
    if (fits(middle)) low = middle;
    else high = middle;
  }
  return low;
}

/** The part of a closed outline that lies in front of the viewer. */
function inFront(corners: RoomPoint[], depthOf: (corner: RoomPoint) => number): RoomPoint[] {
  return corners.flatMap((corner, i) => {
    const previous = corners[(i + corners.length - 1) % corners.length];
    const [before, here] = [depthOf(previous) - NEAR_YD, depthOf(corner) - NEAR_YD];
    const kept = here >= 0 ? [corner] : [];
    if (before >= 0 === here >= 0) return kept;
    const share = before / (before - here);
    return [corner.map((value, axis) => previous[axis] + (value - previous[axis]) * share) as RoomPoint, ...kept];
  });
}
