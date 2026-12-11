import type { CSSProperties } from 'react';
import type { DataGame, GearItem, GearSlot } from '../../../api/types';
import { type EnchantInfo, type ItemInfo, enchantTable, itemTable } from '../../../gameData';
import { specIcon } from '../../../icons';
import { formatInteger } from '../../../i18n/format';
import { t } from '../../../i18n/i18n';
import { GameIcon } from '../../GameIcon';
import { useGameTable } from './useGameTable';

/** Character-sheet order; the shirt and the tabard only appear in the footer. */
const SHEET_SLOTS = [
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

const ITEM_ICON = 30;
const GEM_ICON = 14;

type Table<T> = Map<number, T> | null | undefined;

// Blank while the table loads, so the fallback name never flashes before the real one.
const itemName = (items: Table<ItemInfo>, id: number) => (items === undefined ? '' : (items?.get(id)?.name ?? t('setup.item', { id })));

function qualityColor(info: ItemInfo | undefined): string | undefined {
  const quality = info ? QUALITIES[info.quality] : undefined;
  return quality ? `var(--quality-${quality})` : undefined;
}

export function GearPanel({ gear, game }: { gear: GearItem[]; game: DataGame }) {
  const items = useGameTable(itemTable, game);
  const enchants = useGameTable(enchantTable, game);
  const bySlot = new Map(gear.map((item) => [item.slot, item]));
  const rows = SHEET_SLOTS.flatMap((slot) => {
    const item = bySlot.get(slot);
    return item ? [{ slot, item }] : [];
  });
  const shirt = bySlot.get('shirt');
  const tabard = bySlot.get('tabard');
  const footer = [
    ...(shirt ? [t('setup.shirt', { name: itemName(items, shirt.itemId) })] : []),
    ...(tabard ? [t('setup.tabard', { name: itemName(items, tabard.itemId) })] : []),
  ];
  return (
    <section className="panel po-gear" aria-labelledby="po-gear-title">
      <div className="panel-head panel-head-tight">
        <h2 id="po-gear-title" className="h2">
          {t('setup.gear')}
        </h2>
      </div>
      <div role="table" aria-label={t('setup.items')}>
        {rows.map(({ slot, item }) => (
          <GearRow key={slot} slot={slot} item={item} items={items} enchants={enchants} />
        ))}
      </div>
      {footer.length > 0 && <p className="po-gear-foot">{items !== undefined && footer.join(' · ')}</p>}
    </section>
  );
}

interface RowProps {
  slot: (typeof SHEET_SLOTS)[number];
  item: GearItem;
  items: Table<ItemInfo>;
  enchants: Table<EnchantInfo>;
}

function GearRow({ slot, item, items, enchants }: RowProps) {
  const info = items?.get(item.itemId);
  const name = itemName(items, item.itemId);
  const quality = qualityColor(info);
  return (
    <div role="row" className="po-gear-row" style={quality ? ({ '--quality': quality } as CSSProperties) : undefined}>
      <span role="cell" className="po-gear-slot">
        {t(`setup.slot.${slot}`)}
      </span>
      <span role="cell" className="po-item-icon">
        {info?.icon ? <GameIcon name={name} icon={specIcon(info.icon)} size={ITEM_ICON} /> : <span className="ph-ico po-item-blank" aria-hidden="true" />}
      </span>
      <span role="cell" className="po-item">
        <span className="po-item-name">{name}</span>
        {item.enchantIds
          .filter((id) => id !== 0)
          .map((id, index) => {
            const enchant = enchants?.get(id);
            return (
              <span key={index} className="po-enchant">
                <span className="po-enchant-name">{enchants !== undefined && (enchant?.name ?? <span className="num po-enchant-unknown">{id}</span>)}</span>
                {enchant?.tier != null && (
                  <span className="num po-tier" title={t('setup.enchantTierTitle', { tier: enchant.tier })}>
                    {t('setup.enchantTier', { tier: enchant.tier })}
                  </span>
                )}
              </span>
            );
          })}
      </span>
      <span role="cell" className="po-gems">
        {item.gems.map((gem, index) => {
          const gemInfo = items?.get(gem.itemId);
          const gemName = itemName(items, gem.itemId);
          return (
            <span key={index} className="po-gem" title={gemName}>
              {gemInfo?.icon ? <GameIcon name={gemName} icon={specIcon(gemInfo.icon)} size={GEM_ICON} /> : <span className="ph-ico po-gem-blank" aria-hidden="true" />}
            </span>
          );
        })}
      </span>
      <span role="cell" className="num po-ilvl">
        {formatInteger(item.itemLevel)}
      </span>
    </div>
  );
}
