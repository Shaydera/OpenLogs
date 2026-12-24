import { type RefObject, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { EffectInstance, ReplayData } from '../../api/types';
import { t } from '../../i18n/i18n';
import { type IconRef, iconSrc } from '../../icons';
import { iconTables, loadIconTables, subscribeIconTables } from '../../gameData';
import { useApp } from '../../store';
import { effectsAt } from './effects';
import { drawFlatGround } from './flatGround';
import { unitLabel } from './hudIndex';
import { imagesInView } from './mapArt';
import { replayNow } from './ReplayControls';
import { type Point, flatCamera } from './stageCamera';
import { type StageColors, readStageColors } from './stageColors';
import { type StageIndex, drawStage, effectsOnStage, hitUnit, indexStage, onOtherFloor, placeUnit, placeUnits, stageImage, stageImageFailed } from './stageDraw';
import { wireGestures } from './stageGestures';
import type { StageView } from './stageView';

type StageNotes = { otherFloor: string[]; mapUnavailable: boolean };
const NO_NOTES: StageNotes = { otherFloor: [], mapUnavailable: false };
const notesKey = ({ otherFloor, mapUnavailable }: StageNotes) => JSON.stringify([otherFloor, mapUnavailable]);
const mapArtTable = () => iconTables().mapArt;
const raidMapTable = () => iconTables().raidMaps;

/** The top-down map: units at their logged positions with the effects up. Wheel or pinch zooms, a drag pans, a double click fits, a click selects. */
export function ReplayStage({ data, highlight, selectedEffect = null }: { data: ReplayData; highlight: number[] | null; selectedEffect?: EffectInstance | null }) {
  const host = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const mapArt = useSyncExternalStore(subscribeIconTables, mapArtTable);
  const raidMaps = useSyncExternalStore(subscribeIconTables, raidMapTable);
  const index = useMemo(() => indexStage(data, mapArt, raidMaps), [data, mapArt, raidMaps]);
  const [notes, setNotes] = useState(NO_NOTES);
  const highlighted = useRef<ReadonlySet<number> | null>(null);
  const pickedEffect = useRef<EffectInstance | null>(null);
  const invalidate = useRef<() => void>(() => {});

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
    const stage = mountStage(host.current, canvas.current, data, index, { highlight: highlighted, selectedEffect: pickedEffect }, setNotes);
    invalidate.current = stage.invalidate;
    return () => {
      invalidate.current = () => {};
      stage.dispose();
      setNotes(NO_NOTES);
    };
  }, [data, index]);

  const otherFloorNames = notes.otherFloor.join(t('replay.separator'));
  return (
    <>
      <div ref={host} className="replay-stage" role="application" aria-roledescription={t('replay.stageRole')} aria-label={t('replay.stage')} tabIndex={0}>
        <canvas ref={canvas} />
      </div>
      {(notes.otherFloor.length > 0 || notes.mapUnavailable) && (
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
  picks: { highlight: RefObject<ReadonlySet<number> | null>; selectedEffect: RefObject<EffectInstance | null> },
  onNotes: (notes: StageNotes) => void,
) {
  const ctx = canvas.getContext('2d');
  const root = document.documentElement;
  const camera = flatCamera(index.stageMap.frame ?? index.bounds);
  let w = 0;
  let h = 0;
  let dpr = 1;
  let dirty = true;
  let hover: Point | null = null;
  let colors: StageColors | null = null;
  let colorsKey = '';
  let frameId = 0;
  let shownNotes = notesKey(NO_NOTES);

  const invalidate = () => {
    dirty = true;
  };

  const resize = (width: number, height: number): boolean => {
    const ratio = window.devicePixelRatio || 1;
    if (width === w && height === h && ratio === dpr) return false;
    w = width;
    h = height;
    dpr = ratio;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    camera.resize(w, h);
    dirty = true;
    return true;
  };

  /** The view at `now`, centred on the selected unit while following it, and held while that unit is on another floor. */
  const viewAt = (now: number): StageView => {
    const { selected, follow } = useApp.getState().replay;
    const followed = follow && selected !== null ? index.byActor.get(selected) : undefined;
    const at = followed && !onOtherFloor(index, followed, now) && placeUnit(followed, now);
    if (at) camera.centre(followed, at);
    return camera.view(now);
  };

  const placedAt = (now: number, view = viewAt(now)) => placeUnits(index, now, useApp.getState().replay.filters, view);

  const gestures = wireGestures(element, () => camera, {
    change: invalidate,
    click(at) {
      const hit = hitUnit(placedAt(replayNow()).placed, at.x, at.y);
      if (hit) useApp.getState().selectReplayUnit(hit.stage.unit.actor);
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
    const view = viewAt(now);
    const cam = camera.flat;
    const { placed, otherFloor } = placedAt(now, view);
    const hovered = hover && !gestures.dragging() ? hitUnit(placed, hover.x, hover.y) : null;
    element.style.cursor = gestures.dragging() ? 'grabbing' : hovered ? 'pointer' : '';
    const tables = iconTables();
    const image = (icon: IconRef) => {
      const src = iconSrc(icon, tables);
      return src ? stageImage(src, invalidate) : null;
    };
    const mapInView = replay.layers.map ? imagesInView(index.stageMap.images, cam, w, h) : [];
    const mapImages = mapInView.flatMap(({ url, bounds }) => {
      const loaded = stageImage(url, invalidate);
      return loaded ? [{ image: loaded, bounds }] : [];
    });
    const mapUnavailable = mapInView.length > 0 && mapInView.every(({ url }) => stageImageFailed(url));
    report({ otherFloor: otherFloor.map((stage) => unitLabel(stage.unit)), mapUnavailable });
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    drawFlatGround(ctx, { cam, w, h, colors, layers: replay.layers, mapImages });
    drawStage(ctx, {
      view,
      t: now,
      colors,
      index,
      placed,
      layers: replay.layers,
      selected: replay.selected,
      highlight: picks.highlight.current,
      hover: hovered,
      effects: replay.layers.effects ? effectsOnStage(index, effectsAt(data, now), now) : [],
      selectedEffect: picks.selectedEffect.current,
      image,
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

  return {
    invalidate,
    dispose() {
      cancelAnimationFrame(frameId);
      observer?.disconnect();
      unsubscribe();
      unsubscribeIcons();
      gestures.dispose();
    },
  };
}
