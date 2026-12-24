import { expect, it } from 'vitest';
import { flatView } from './stageView';

it('the flat view puts a circle’s box around its radius', () => {
  const circle = flatView({ cx: 100, cy: 200, scale: 5 }, 640, 480).circle(100, 200, 10);

  expect(circle).toMatchObject({ left: 270, right: 370, top: 190, bottom: 290 });
});
