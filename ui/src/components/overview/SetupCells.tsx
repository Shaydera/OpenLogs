import type { CSSProperties } from 'react';
import type { DataGame, GearItem } from '../../api/types';
import type { EnchantInfo, ItemInfo } from '../../gameData';
import { specIcon } from '../../icons';
import { formatInteger } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { GameIcon, MonogramTile } from '../GameIcon';
import { type Table, SHEET_SLOTS, enchantLines, itemName, qualityColor } from '../player/overview/gearModel';
import type { PlacedNode, PlacedTree } from '../player/overview/talentModel';
import { talentRows } from './setupTableModel';

const TALENT_FACE = 20;
const ITEM_FACE = 20;

export function TalentCell({ tree, game }: { tree: PlacedTree | null; game: DataGame }) {
  if (!tree) return <td />;
  return (
    <td>
      {game === 'forever' && (
        <span className="setup-tree-head">
          <span className="setup-tree-name">{tree.name}</span>
          <span className="num setup-tree-points">{formatInteger(tree.points)}</span>
        </span>
      )}
      <ul className="plain setup-talents" aria-label={tree.name}>
        {talentRows(tree).map((row) => (
          <li key={row[0].id}>
            <ul className="plain setup-talent-row">
              {row.map((node) => (
                <Talent key={node.id} node={node} />
              ))}
            </ul>
          </li>
        ))}
      </ul>
    </td>
  );
}

function Talent({ node }: { node: PlacedNode }) {
  const title = [t('setupTable.talent', { name: node.name, rank: node.rank, max: node.maxRank }), ...(node.kind === 'choice' ? [t('setupTable.choice')] : [])].join(' · ');
  return (
    <li className={node.kind === 'choice' ? 'setup-talent setup-talent-choice' : 'setup-talent'} title={title}>
      <span className="setup-talent-face">
        {node.icon ? <GameIcon icon={specIcon(node.icon)} name={node.name} size={TALENT_FACE} /> : <MonogramTile name={node.name} size={TALENT_FACE} />}
      </span>
      {node.maxRank > 1 && (
        <span className="num setup-rank" aria-hidden="true">
          {node.rank}
        </span>
      )}
      <span className="sr-only">{title}</span>
    </li>
  );
}

interface GearProps {
  gear: GearItem[];
  items: Table<ItemInfo>;
  enchants: Table<EnchantInfo>;
}

export function GearCell({ gear, items, enchants }: GearProps) {
  const bySlot = new Map(gear.map((item) => [item.slot, item]));
  const shown = SHEET_SLOTS.flatMap((slot) => bySlot.get(slot) ?? []);
  return (
    <td>
      <ul className="plain setup-gear" aria-label={t('setupTable.gear')}>
        {shown.map((item) => (
          <Item key={item.slot} item={item} items={items} enchants={enchants} />
        ))}
      </ul>
    </td>
  );
}

function Item({ item, items, enchants }: { item: GearItem; items: Table<ItemInfo>; enchants: Table<EnchantInfo> }) {
  const info = items?.get(item.itemId);
  const name = itemName(items, item.itemId);
  const quality = qualityColor(info);
  const lines = itemLines(item, name, items, enchants);
  return (
    <li className="setup-item" title={lines.join('\n')} style={quality ? ({ '--quality': quality } as CSSProperties) : undefined}>
      {info?.icon ? <GameIcon icon={specIcon(info.icon)} name={name} size={ITEM_FACE} /> : <MonogramTile name={name} size={ITEM_FACE} />}
      <span className="sr-only">{lines.join(' · ')}</span>
    </li>
  );
}

function itemLines(item: GearItem, name: string, items: Table<ItemInfo>, enchants: Table<EnchantInfo>): string[] {
  const enchantTexts = enchantLines(item, enchants).flatMap(({ id, name: enchantName, tier }) => {
    if (enchantName === undefined) return [];
    const label = enchantName ?? String(id);
    return [tier === null ? label : `${label} (${t('setup.enchantTier', { tier })})`];
  });
  const gemNames = item.gems.map((gem) => itemName(items, gem.itemId)).filter((gemName) => gemName !== '');
  return [t('setupTable.item', { name, ilvl: formatInteger(item.itemLevel) }), ...enchantTexts, ...gemNames];
}
