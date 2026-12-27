import { type RefObject, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { EffectInstance, RaidRoom, ReplayData } from '../../api/types';
import { t } from '../../i18n/i18n';
import { type IconRef, iconSrc } from '../../icons';
import { iconTables, loadIconTables, subscribeIconTables } from '../../gameData';
import { useApp } from '../../store';
import { effectsAt } from './effects';
import { drawFlatGround } from './flatGround';
import { unitLabel } from './hudIndex';
import { replayEnd } from './replayEnd';
import { imagesInView } from './mapArt';
import { replayNow } from './ReplayControls';
import type { OpenRoom } from './room/openRoom';
import { type Point, type StageCamera, flatCamera } from './stageCamera';
import { type StageColors, readStageColors } from './stageColors';
import { type DrawnPlates, type PlacedUnit, type StageIndex, drawStage, effectsOnStage, hitUnit, indexStage, onEveryFloor, onOtherFloor, placeUnit, placeUnits, shownUnits, stageImage, stageImageFailed } from './stageDraw';
import { wireGestures } from './stageGestures';
import type { StageView } from './stageView';
import type { ReplayRoom } from './useReplayRoom';

type StageNotes = { otherFloor: string[]; mapUnavailable: boolean; roomLoading: boolean };
const NO_NOTES: StageNotes = { otherFloor: [], mapUnavailable: false, roomLoading: false };
const notesKey = ({ otherFloor, mapUnavailable, roomLoading }: StageNotes) => JSON.stringify([otherFloor, mapUnavailable, roomLoading]);
const mapArtTable = () => iconTables().mapArt;
const raidMapTable = () => iconTables().raidMaps;

type StageView3D = Pick<ReplayRoom, 'room' | 'problem' | 'fail'>;
const FLAT: StageView3D = { room: null, problem: null, fail: () => {} };

/**
 * The top-down map, or the boss's room in 3D: units at their logged positions with the effects up. Wheel or pinch zooms, a drag moves
 * the map or turns the room (the right button or two fingers move it), a double click fits, a click selects.
 */
export function ReplayStage({
  data,
  highlight,
  selectedEffect = null,
  view: { room, problem, fail } = FLAT,
  kill = false,
}: {
  data: ReplayData;
  highlight: number[] | null;
  selectedEffect?: EffectInstance | null;
  view?: StageView3D;
  /** Whether the pull is one, whose bosses die at its end. */
  kill?: boolean;
}) {
  const host = useRef<HTMLDivElement>(null);
  const roomHost = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const mapArt = useSyncExternalStore(subscribeIconTables, mapArtTable);
  const raidMaps = useSyncExternalStore(subscribeIconTables, raidMapTable);
  const index = useMemo(() => indexStage(data, mapArt, raidMaps), [data, mapArt, raidMaps]);
  const [notes, setNotes] = useState(NO_NOTES);
  const highlighted = useRef<ReadonlySet<number> | null>(null);
  const pickedEffect = useRef<EffectInstance | null>(null);
  const isKill = useRef(kill);
  isKill.current = kill;
  const invalidate = useRef<() => void>(() => {});
  const mounted = useRef<ReturnType<typeof mountStage> | null>(null);
  const onRoomFailed = useRef(fail);
  onRoomFailed.current = fail;

  useEffect(() => {
    highlighted.current = highlight && new Set(highlight);
    invalidate.current();
  }, [highlight]);

  useEffect(() => {
    pickedEffect.current = selectedEffect;
    invalidate.current();
  }, [selectedEffect]);

  useEffect(loadIconTables, []);

  useEffect(() => {
    if (!host.current || !canvas.current) return;
    const stage = mountStage(host.current, canvas.current, data, index, { highlight: highlighted, selectedEffect: pickedEffect, isKill }, setNotes);
    invalidate.current = stage.invalidate;
    mounted.current = stage;
    return () => {
      invalidate.current = () => {};
      mounted.current = null;
      stage.dispose();
      setNotes(NO_NOTES);
    };
  }, [data, index]);

  useEffect(() => {
    if (!room || !roomHost.current) return;
    return mounted.current?.enterRoom(room, roomHost.current, () => onRoomFailed.current());
  }, [room, data, index]);

  const otherFloorNames = notes.otherFloor.join(t('replay.separator'));
  return (
    <>
      <div ref={host} className="replay-stage" role="application" aria-roledescription={t('replay.stageRole')} aria-label={t('replay.stage')} tabIndex={0}>
        <div ref={roomHost} />
        <canvas ref={canvas} />
      </div>
      {(notes.otherFloor.length > 0 || notes.mapUnavailable || notes.roomLoading || problem) && (
        <div className="hud-notes">
          {notes.otherFloor.length > 0 && (
            <span
              className="hud-note hud-note-floor"
              role="note"
              tabIndex={0}
              title={otherFloorNames}
              aria-label={t('replay.otherFloorNamed', { count: notes.otherFloor.length, names: otherFloorNames })}
            >
              {t('replay.otherFloor', { count: notes.otherFloor.length })}
            </span>
          )}
          {notes.mapUnavailable && <span className="hud-note">{t('replay.mapUnavailable')}</span>}
          {notes.roomLoading && <span className="hud-note">{t('replay.roomLoading')}</span>}
          {problem && <span className="hud-note">{t(problem === 'missing' ? 'replay.roomMissing' : 'replay.roomUnavailable')}</span>}
        </div>
      )}
    </>
  );
}

/** Draws the stage in an animation frame loop from the clock and the store, without React renders, and wires its gestures. */
function mountStage(
  element: HTMLDivElement,
  canvas: HTMLCanvasElement,
  data: ReplayData,
  index: StageIndex,
  picks: { highlight: RefObject<ReadonlySet<number> | null>; selectedEffect: RefObject<EffectInstance | null>; isKill: RefObject<boolean> },
  onNotes: (notes: StageNotes) => void,
) {
  const ctx = canvas.getContext('2d');
  const root = document.documentElement;
  const map = flatCamera(index.stageMap.frame ?? index.bounds);
  const sinceEnd = replayEnd(data.durationMs);
  let openRoom: OpenRoom | null = null;
  let roomLoading = false;
  let plates: DrawnPlates | null = null;
  let w = 0;
  let h = 0;
  let dpr = 1;
  let dirty = true;
  let killIsOver = false;
  let hover: Point | null = null;
  let colors: StageColors | null = null;
  let colorsKey = '';
  let frameId = 0;
  let shownNotes = notesKey(NO_NOTES);

  const invalidate = () => {
    dirty = true;
  };
  const camera = (): StageCamera => openRoom?.camera ?? map;
  const shown = (): StageIndex => (openRoom ? onEveryFloor(openRoom.index) : index);

  const resize = (width: number, height: number): boolean => {
    const ratio = window.devicePixelRatio || 1;
    if (width === w && height === h && ratio === dpr) return false;
    w = width;
    h = height;
    dpr = ratio;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    map.resize(w, h);
    openRoom?.camera.resize(w, h);
    dirty = true;
    return true;
  };

  /** The view at `now`, centred on the selected unit while following it, and held while that unit is on another floor. */
  const viewAt = (now: number): StageView => {
    const { selected, follow, layers } = useApp.getState().replay;
    const followed = follow && selected !== null ? shown().byActor.get(selected) : undefined;
    const at = followed && !onOtherFloor(shown(), followed, now) && placeUnit(followed, now);
    if (at) camera().centre(followed, at, now);
    return camera().view(now, { killIsOver, casts: layers.casts });
  };

  const placedAt = (now: number, view = viewAt(now)) => placeUnits(shown(), now, useApp.getState().replay.filters, view);

  /** The unit under a pointer; the nameplates lie on top of the icons. */
  const unitAt = (placed: PlacedUnit[], at: Point): PlacedUnit | null => {
    const named = plates?.hit(at) ?? null;
    return placed.find(({ stage }) => stage.unit.actor === named) ?? hitUnit(placed, at.x, at.y);
  };

  const gestures = wireGestures(element, camera, {
    change: invalidate,
    click(at) {
      const unit = unitAt(placedAt(replayNow()).placed, at);
      if (unit) useApp.getState().selectReplayUnit(unit.stage.unit.actor);
    },
    hover(at) {
      hover = at;
      dirty = true;
    },
  });

  const report = (notes: StageNotes) => {
    const key = notesKey(notes);
    if (key === shownNotes) return;
    shownNotes = key;
    onNotes(notes);
  };

  const draw = () => {
    if (!ctx || !colors || w <= 0 || h <= 0) return;
    const now = replayNow();
    const { replay } = useApp.getState();
    const endedForMs = sinceEnd({ now, playing: replay.playing }, performance.now());
    killIsOver = picks.isKill.current && endedForMs !== null;
    const view = viewAt(now);
    const cam = map.flat;
    const { placed, otherFloor } = placedAt(now, view);
    const hovered = hover && !gestures.dragging() ? unitAt(placed, hover) : null;
    element.style.cursor = gestures.dragging() ? 'grabbing' : hovered ? 'pointer' : '';
    const tables = iconTables();
    const image = (icon: IconRef) => {
      const src = iconSrc(icon, tables);
      return src ? stageImage(src, invalidate) : null;
    };
    const mapInView = replay.layers.map && !openRoom ? imagesInView(index.stageMap.images, cam, w, h) : [];
    const mapImages = mapInView.flatMap(({ url, bounds }) => {
      const loaded = stageImage(url, invalidate);
      return loaded ? [{ image: loaded, bounds }] : [];
    });
    const mapUnavailable = mapInView.length > 0 && mapInView.every(({ url }) => stageImageFailed(url));
    report({ otherFloor: otherFloor.map((stage) => unitLabel(stage.unit)), mapUnavailable, roomLoading: roomLoading || (openRoom?.loading ?? false) });
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (openRoom) {
      openRoom.render({ w, h, ratio: dpr, t: now, units: shownUnits(shown(), now, replay.filters), endedForMs, isKill: picks.isKill.current });
      if (endedForMs !== null && endedForMs < openRoom.longestFallMs) dirty = true;
    } else drawFlatGround(ctx, { cam, w, h, colors, layers: replay.layers, mapImages });
    plates = drawStage(ctx, {
      view,
      t: now,
      colors,
      index: shown(),
      placed,
      layers: replay.layers,
      selected: replay.selected,
      highlight: picks.highlight.current,
      hover: hovered,
      effects: replay.layers.effects ? effectsOnStage(shown(), effectsAt(data, now), now) : [],
      selectedEffect: picks.selectedEffect.current,
      image,
      drawPlates: openRoom?.drawPlates ?? null,
    });
  };

  const themeKey = () => `${root.dataset.theme}/${root.dataset.mode}`;

  const drawNow = () => {
    if (!colors || themeKey() !== colorsKey) {
      colors = readStageColors(root);
      colorsKey = themeKey();
    }
    dirty = false;
    draw();
  };

  const frame = () => {
    frameId = requestAnimationFrame(frame);
    resize(w, h);
    if (dirty || useApp.getState().replay.playing || themeKey() !== colorsKey) drawNow();
  };

  const box = element.getBoundingClientRect();
  resize(box.width, box.height);
  const observer =
    typeof ResizeObserver === 'undefined'
      ? null
      : new ResizeObserver(([entry]) => {
          // Resizing clears the canvas; drawing now instead of next frame keeps it from flashing blank while dragged.
          if (resize(entry.contentRect.width, entry.contentRect.height)) drawNow();
        });
  observer?.observe(element);
  const unsubscribe = useApp.subscribe(invalidate);
  const unsubscribeIcons = subscribeIconTables(invalidate);
  frameId = requestAnimationFrame(frame);

  /** Shows `room` on a canvas inside `roomElement` once it has loaded; `onFailed` when it cannot be shown (any longer). Returns the way back to the map. */
  const enterRoom = (room: RaidRoom, roomElement: HTMLElement, onFailed: () => void) => {
    const leaving = new AbortController();
    const leave = () => {
      if (leaving.signal.aborted) return;
      leaving.abort();
      openRoom?.canvas.remove();
      openRoom?.dispose();
      openRoom = null;
      roomLoading = false;
      dirty = true;
    };
    const fail = () => {
      if (leaving.signal.aborted) return;
      leave();
      onFailed();
    };
    const enter = async () => {
      const module = await import('./room/openRoom');
      leaving.signal.throwIfAborted();
      const opened = await module.openRoom({ room, masks: iconTables().raidRooms?.masks ?? [], models: iconTables().raidRooms?.models ?? {}, players: iconTables().raidRooms?.players ?? {}, index, onChange: invalidate, onLost: fail, signal: leaving.signal });
      if (leaving.signal.aborted) {
        opened.dispose();
        return;
      }
      opened.camera.resize(w, h);
      roomElement.append(opened.canvas);
      openRoom = opened;
      roomLoading = false;
      dirty = true;
    };
    roomLoading = true;
    dirty = true;
    enter().catch(fail);
    return leave;
  };

  return {
    invalidate,
    enterRoom,
    dispose() {
      cancelAnimationFrame(frameId);
      observer?.disconnect();
      unsubscribe();
      unsubscribeIcons();
      gestures.dispose();
    },
  };
}
