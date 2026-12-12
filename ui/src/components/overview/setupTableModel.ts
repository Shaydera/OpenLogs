import type { DataGame, PlayerRef, SetupRow, SetupSnapshot } from '../../api/types';
import type { TalentLayout } from '../../gameData';
import type { MessageKey } from '../../i18n/i18n';
import type { PlacedNode, PlacedTree } from '../player/overview/talentModel';
import { ROLE_ORDER, roleTitleKey, sortedRoster } from './players';

export interface SetupGroup {
  title: MessageKey;
  players: PlayerRef[];
}

export function talentRows(tree: PlacedTree): PlacedNode[][] {
  const chosen = tree.nodes.filter((placed) => placed.chosen).sort((a, b) => a.y - b.y || a.x - b.x);
  const rows: PlacedNode[][] = [];
  for (const placed of chosen) {
    const row = rows.at(-1);
    if (row && row[0].y === placed.y) row.push(placed);
    else rows.push([placed]);
  }
  return rows;
}

export function talentColumns(layout: TalentLayout, placed: PlacedTree[], game: DataGame): (PlacedTree | null)[] {
  if (game === 'forever') return placed;
  const byId = (id: number | undefined) => placed.find((tree) => tree.id === id) ?? null;
  const heroIds = new Set(layout.hero.map((tree) => tree.id));
  return [byId(layout.trees[0]?.id), placed.find((tree) => heroIds.has(tree.id)) ?? null, byId(layout.trees[1]?.id)];
}

export function setupGroups(players: PlayerRef[], game: DataGame, classNames: Map<number, string>): SetupGroup[] {
  if (game === 'forever') {
    const classOf = (player: PlayerRef) => classNames.get(player.actorId);
    const sorted = [...players].sort((a, b) => {
      const classA = classOf(a);
      const classB = classOf(b);
      if (classA !== classB) return classA === undefined ? 1 : classB === undefined ? -1 : classA.localeCompare(classB);
      return a.name.localeCompare(b.name);
    });
    return [{ title: 'setupTable.players', players: sorted }];
  }
  const roster = sortedRoster({ players });
  return ROLE_ORDER.map((role) => ({
    title: roleTitleKey(role),
    players: roster.filter((player) => player.role === role),
  })).filter((group) => group.players.length > 0);
}

/** The snapshot kind most logged rows share; `null` when no row is logged. */
export function commonSnapshot(rows: SetupRow[]): SetupSnapshot['kind'] | null {
  const counts = new Map<SetupSnapshot['kind'], number>();
  for (const row of rows) if (row.setup.kind === 'logged') counts.set(row.setup.snapshot.kind, (counts.get(row.setup.snapshot.kind) ?? 0) + 1);
  let common: SetupSnapshot['kind'] | null = null;
  for (const [kind, count] of counts) if (common === null || count > counts.get(common)!) common = kind;
  return common;
}
