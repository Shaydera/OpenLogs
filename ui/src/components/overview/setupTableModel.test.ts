import { describe, expect, it } from 'vitest';
import type { PlayerRef, Role, TalentPick } from '../../api/types';
import type { LayoutNode, LayoutTree, TalentLayout } from '../../gameData';
import { placeTrees } from '../player/overview/talentModel';
import { setupGroups, talentColumns, talentRows } from './setupTableModel';

const SPACING = 44;
const NODE = 34;

const node = (id: number, col: number, row: number): LayoutNode => ({
  id,
  col,
  row,
  kind: 'single',
  entries: [{ id: id * 10, name: `Talent ${id}`, icon: null, maxRank: 1 }],
});
const tree = (id: number, name: string, nodes: LayoutNode[]): LayoutTree => ({ id, name, nodes, edges: [] });

const classTree = tree(1, 'Warden', [node(1, 0, 0), node(2, 1, 0), node(3, 0, 1), node(4, 1, 1)]);
const specTree = tree(2, 'Thornweaver', [node(5, 0, 0)]);
const heroA = tree(10, 'Grovecaller', [node(11, 0, 0)]);
const heroB = tree(20, 'Stormbinder', [node(21, 0, 0)]);
const layout: TalentLayout = {
  trees: [classTree, specTree],
  hero: [heroA, heroB],
  heroChoices: [
    { node: 9, entry: 91, tree: 10 },
    { node: 9, entry: 92, tree: 20 },
  ],
};

const pick = (nodeId: number, entry: number): TalentPick => ({ node: nodeId, entry, rank: 1 });

const player = (actorId: number, name: string, role: Role | null): PlayerRef => ({
  actorId,
  name,
  specId: null,
  specName: null,
  specIcon: null,
  classId: null,
  classToken: null,
  role,
});

describe('talentRows', () => {
  it('groups the chosen nodes by row in column order and leaves out unchosen ones', () => {
    const { trees } = placeTrees(layout, [pick(3, 30), pick(2, 20), pick(1, 10)], 'retail', SPACING, NODE);
    const rows = talentRows(trees[0]).map((row) => row.map((placed) => placed.id));
    expect(rows).toEqual([[1, 2], [3]]);
  });
});

describe('talentColumns', () => {
  it('puts the picked hero tree in the middle and shows no icon for the hero choice pick', () => {
    const { trees } = placeTrees(layout, [pick(1, 10), pick(9, 92), pick(21, 210), pick(5, 50)], 'retail', SPACING, NODE);
    const columns = talentColumns(layout, trees, 'retail');
    expect(columns.map((column) => column?.name)).toEqual(['Warden', 'Stormbinder', 'Thornweaver']);
    const icons = columns.flatMap((column) => (column ? talentRows(column).flat() : []));
    expect(icons.map((placed) => placed.id)).toEqual([1, 21, 5]);
  });

  it('leaves the hero column empty when no hero tree is drawn', () => {
    const { trees } = placeTrees(layout, [pick(1, 10), pick(5, 50)], 'retail', SPACING, NODE);
    expect(talentColumns(layout, trees, 'retail').map((column) => column?.name ?? null)).toEqual(['Warden', null, 'Thornweaver']);
  });
});

describe('setupGroups', () => {
  it('groups WoW Forever players by class, then name', () => {
    const players = [player(1, 'Zed', null), player(2, 'Bram', null), player(3, 'Alva', null), player(4, 'Cole', null)];
    const classNames = new Map([
      [1, 'Warrior'],
      [2, 'Warrior'],
      [3, 'Mage'],
    ]);
    const groups = setupGroups(players, 'forever', classNames);
    expect(groups).toHaveLength(1);
    expect(groups[0].title).toBe('setupTable.players');
    expect(groups[0].players.map((entry) => entry.name)).toEqual(['Alva', 'Bram', 'Zed', 'Cole']);
  });

  it('groups retail players by role, dropping empty groups', () => {
    const players = [player(1, 'Unk', null), player(2, 'Dps', 'damage'), player(3, 'Tank', 'tank')];
    const groups = setupGroups(players, 'retail', new Map());
    expect(groups.map((group) => group.title)).toEqual(['role.tank', 'role.damage', 'role.unknown']);
    expect(groups.map((group) => group.players.map((entry) => entry.name))).toEqual([['Tank'], ['Dps'], ['Unk']]);
  });
});
