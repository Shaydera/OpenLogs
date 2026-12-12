import { describe, expect, it } from 'vitest';
import type { GearItem } from '../../../api/types';
import { enchantLines } from './gearModel';

const item: GearItem = { slot: 'head', itemId: 1, itemLevel: 639, enchantIds: [7, 0, 8], gems: [] };

describe('enchantLines', () => {
  it('lists the logged enchants by name, by ID when the table lacks one, and without names while it loads', () => {
    const enchants = new Map([[7, { name: 'Radiant Mastery', tier: 3 }]]);
    expect(enchantLines(item, enchants)).toEqual([
      { id: 7, name: 'Radiant Mastery', tier: 3 },
      { id: 8, name: null, tier: null },
    ]);
    expect(enchantLines(item, undefined).map((line) => line.name)).toEqual([undefined, undefined]);
  });
});
