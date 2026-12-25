import type { ReplayLayers } from '../../store';
import { t } from '../../i18n/i18n';
import { type Camera, gridStep, toScreen, toWorld } from './camera';
import type { MapBoundsYd } from './mapArt';
import { type StageColors, stageFont } from './stageColors';
import type { ScreenPoint } from './stageView';

/** What lies under the units on the flat map. */
export interface FlatGround {
  cam: Camera;
  w: number;
  h: number;
  colors: StageColors;
  layers: ReplayLayers;
  /** The loaded map images in view; empty while the map layer is off. */
  mapImages: { image: HTMLImageElement; bounds: MapBoundsYd }[];
}

/** Map images are drawn this much larger on each side, or the smoothed edges between neighbours would show as a line. */
const TILE_BLEED_PX = 0.5;

/** Where a map image with `bounds` lands on screen: its top-left corner and the screen vectors along its top and left edges. */
export function mapArtOnScreen(cam: Camera, bounds: MapBoundsYd, w: number, h: number): { origin: ScreenPoint; right: ScreenPoint; down: ScreenPoint } {
  const origin = toScreen(cam, bounds.maxX, bounds.maxY, w, h);
  const topRight = toScreen(cam, bounds.maxX, bounds.minY, w, h);
  const bottomLeft = toScreen(cam, bounds.minX, bounds.maxY, w, h);
  return { origin, right: [topRight[0] - origin[0], topRight[1] - origin[1]], down: [bottomLeft[0] - origin[0], bottomLeft[1] - origin[1]] };
}

/** The map images placed by their bounds, under a veil in the plot colour so units and effects keep their contrast. */
function drawMapArt(ctx: CanvasRenderingContext2D, { w, h, cam, colors, mapImages }: FlatGround) {
  for (const { image, bounds } of mapImages) {
    const { naturalWidth, naturalHeight } = image;
    const { origin, right, down } = mapArtOnScreen(cam, bounds, w, h);
    const bleedX = (TILE_BLEED_PX * naturalWidth) / Math.hypot(...right);
    const bleedY = (TILE_BLEED_PX * naturalHeight) / Math.hypot(...down);
    ctx.save();
    ctx.transform(right[0] / naturalWidth, right[1] / naturalWidth, down[0] / naturalHeight, down[1] / naturalHeight, origin[0], origin[1]);
    ctx.drawImage(image, -bleedX, -bleedY, naturalWidth + 2 * bleedX, naturalHeight + 2 * bleedY);
    ctx.restore();
  }
  ctx.save();
  ctx.fillStyle = colors.mapDim;
  ctx.fillRect(0, 0, w, h);
  ctx.restore();
}

function drawGrid(ctx: CanvasRenderingContext2D, { w, h, cam, colors }: FlatGround) {
  const step = gridStep(cam.scale);
  const corners = [toWorld(cam, 0, 0, w, h), toWorld(cam, w, h, w, h), toWorld(cam, 0, h, w, h), toWorld(cam, w, 0, w, h)];
  const xs = corners.map(([x]) => x);
  const ys = corners.map(([, y]) => y);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const crisp = (v: number) => Math.round(v) + 0.5;
  ctx.save();
  ctx.strokeStyle = colors.muted;
  ctx.globalAlpha = 0.08;
  ctx.lineWidth = 1;
  ctx.beginPath();
  const line = (x0: number, y0: number, x1: number, y1: number) => {
    const [ax, ay] = toScreen(cam, x0, y0, w, h);
    const [bx, by] = toScreen(cam, x1, y1, w, h);
    ctx.moveTo(crisp(ax), crisp(ay));
    ctx.lineTo(crisp(bx), crisp(by));
  };
  for (let x = Math.ceil(minX / step) * step; x <= maxX; x += step) line(x, minY, x, maxY);
  for (let y = Math.ceil(minY / step) * step; y <= maxY; y += step) line(minX, y, maxX, y);
  ctx.stroke();
  ctx.restore();
}

function drawScaleBar(ctx: CanvasRenderingContext2D, { h, cam, colors }: FlatGround) {
  const step = gridStep(cam.scale);
  const barPx = step * cam.scale;
  const x0 = 14.5;
  const y0 = Math.round(h - 14) + 0.5;
  ctx.save();
  ctx.strokeStyle = colors.muted;
  ctx.fillStyle = colors.muted;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(x0, y0 - 4);
  ctx.lineTo(x0, y0);
  ctx.lineTo(x0 + barPx, y0);
  ctx.lineTo(x0 + barPx, y0 - 4);
  ctx.stroke();
  ctx.font = stageFont(400, 11, colors.fontText);
  ctx.textBaseline = 'bottom';
  ctx.fillText(t('unit.yards', { value: step }), x0 + 2, y0 - 4);
  ctx.restore();
}

/** The map images, the grid without one or when its layer is on, and the scale bar. */
export function drawFlatGround(ctx: CanvasRenderingContext2D, ground: FlatGround) {
  const artShown = ground.mapImages.length > 0;
  if (artShown) drawMapArt(ctx, ground);
  if (ground.layers.grid || !artShown) drawGrid(ctx, ground);
  drawScaleBar(ctx, ground);
}
