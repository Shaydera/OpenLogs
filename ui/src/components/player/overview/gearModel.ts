import type { GearItem, GearSlot } from '../../../api/types';
import type { EnchantInfo, ItemInfo } from '../../../gameData';
import { t } from '../../../i18n/i18n';

export type Table<T> = Map<number, T> | null | undefined;

/** Character-sheet order; the shirt and the tabard only appear in the footer. */
export const SHEET_SLOTS = [
  'head',
  'neck',
  'shoulder',
  'back',
  'chest',
  'wrist',
  'hands',
  'waist',
  'legs',
  'feet',
  'finger1',
  'finger2',
  'trinket1',
  'trinket2',
  'mainHand',
  'offHand',
  'ranged',
] as const satisfies readonly GearSlot[];

/** The game's item quality IDs, in order. */
const QUALITIES = ['poor', 'common', 'uncommon', 'rare', 'epic', 'legendary', 'artifact', 'heirloom'];

// Blank while the table loads, so the fallback name never flashes before the real one.
export const itemName = (items: Table<ItemInfo>, id: number) => (items === undefined ? '' : (items?.get(id)?.name ?? t('setup.item', { id })));

export function qualityColor(info: ItemInfo | undefined): string | undefined {
  const quality = info ? QUALITIES[info.quality] : undefined;
  return quality ? `var(--quality-${quality})` : undefined;
}

export interface EnchantLine {
  id: number;
  /** `undefined` while the enchant table loads; `null` when it lacks the enchant, which then shows by ID. */
  name: string | null | undefined;
  tier: number | null;
}

export function enchantLines(item: GearItem, enchants: Table<EnchantInfo>): EnchantLine[] {
  return item.enchantIds
    .filter((id) => id !== 0)
    .map((id) => {
      const enchant = enchants?.get(id);
      return { id, name: enchants === undefined ? undefined : (enchant?.name ?? null), tier: enchant?.tier ?? null };
    });
}
