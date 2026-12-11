import { describe, expect, it } from 'vitest';
import type { TalentPick } from '../../../api/types';
import type { LayoutNode, LayoutTree, TalentLayout } from '../../../gameData';
import { placeTrees } from './talentModel';

const SPACING = 44;
const NODE = 34;

const node = (id: number, col: number, row: number, kind: LayoutNode['kind'] = 'single', entries: [number, string, number][] = [[id * 10, `Talent ${id}`, 1]]): LayoutNode => ({
  id,
  col,
  row,
  kind,
  entries: entries.map(([entryId, name, maxRank]) => ({ id: entryId, name, icon: null, maxRank })),
});

const tree = (id: number, name: string, nodes: LayoutNode[], edges: [number, number][] = []): LayoutTree => ({ id, name, nodes, edges });

const classTree = tree(1, 'Warden', [node(1, 0, 0), node(2, 0, 1), node(3, 1, 1, 'tiered', [[30, 'Deep Roots', 2], [31, 'Deeper Roots', 1]])], [
  [1, 2],
  [1, 3],
]);
const specTree = tree(2, 'Thornweaver', [node(4, 0, 0), node(5, 1, 0, 'choice', [[50, 'Briar Lash', 1], [51, 'Bramble Ward', 1]])]);
const heroA = tree(10, 'Grovecaller', [node(11, 0, 0)]);
const heroB = tree(20, 'Stormbinder', [node(21, 0, 0), node(22, 1, 0)]);
const heroChoices = [
  { node: 9, entry: 91, tree: 10 },
  { node: 9, entry: 92, tree: 20 },
];
const layout: TalentLayout = { trees: [classTree, specTree], hero: [heroA, heroB], heroChoices };

const pick = (nodeId: number, entry: number, rank = 1): TalentPick => ({ node: nodeId, entry, rank });

const ids = (pairs: [{ id: number }, { id: number }][]) => pairs.map(([a, b]) => [a.id, b.id]);

describe('placeTrees', () => {
  it('edges_light_only_between_chosen_nodes', () => {
    const { trees } = placeTrees(layout, [pick(1, 10), pick(2, 20)], 'retail', SPACING, NODE);
    expect(ids(trees[0].edgesOn)).toEqual([[1, 2]]);
    expect(ids(trees[0].edgesOff)).toEqual([[1, 3]]);
  });

  it('tree_points_sum_the_logged_ranks', () => {
    const { trees } = placeTrees(layout, [pick(1, 10), pick(3, 30, 2), pick(3, 31, 1), pick(4, 40)], 'retail', SPACING, NODE);
    expect(trees.map((placed) => placed.points)).toEqual([4, 1]);
    const tiered = trees[0].nodes.find((placed) => placed.id === 3);
    expect(tiered).toMatchObject({ rank: 3, maxRank: 3, chosen: true, name: 'Deeper Roots' });
  });

  it('choice_node_shows_the_picked_side', () => {
    const { trees } = placeTrees(layout, [pick(5, 51)], 'retail', SPACING, NODE);
    expect(trees[1].nodes.find((placed) => placed.id === 5)).toMatchObject({ kind: 'choice', name: 'Bramble Ward', rank: 1, chosen: true });
    const { trees: unpicked } = placeTrees(layout, [], 'retail', SPACING, NODE);
    expect(unpicked[1].nodes.find((placed) => placed.id === 5)).toMatchObject({ name: 'Briar Lash', rank: 0, chosen: false });
  });

  it('only_the_hero_tree_with_picks_is_drawn', () => {
    const { trees } = placeTrees(layout, [pick(1, 10), pick(22, 220), pick(4, 40)], 'retail', SPACING, NODE);
    expect(trees.map((placed) => placed.name)).toEqual(['Warden', 'Stormbinder', 'Thornweaver']);
    expect(trees[1]).toMatchObject({ points: 1, width: SPACING + NODE, height: NODE });
    expect(trees[1].nodes.map((placed) => [placed.id, placed.x, placed.y])).toEqual([
      [21, 0, 0],
      [22, SPACING, 0],
    ]);
  });

  it('the_hero_choice_pick_names_the_drawn_hero_tree_and_is_no_point', () => {
    const { trees, unknown, points } = placeTrees(layout, [pick(1, 10), pick(9, 92), pick(4, 40)], 'retail', SPACING, NODE);
    expect(trees.map((placed) => placed.name)).toEqual(['Warden', 'Stormbinder', 'Thornweaver']);
    expect(unknown).toEqual([]);
    expect(points).toBe(2);
  });

  it('picks_outside_the_layout_are_listed_as_unknown', () => {
    const outside = pick(99, 990);
    const otherSide = pick(5, 52);
    const { trees, unknown } = placeTrees(layout, [pick(1, 10), outside, otherSide], 'retail', SPACING, NODE);
    expect(unknown).toEqual([outside, otherSide]);
    expect(trees[1].points).toBe(0);
  });

  it('nodes_sharing_a_position_draw_the_one_with_logged_points', () => {
    const shared = tree(3, 'Wildstalker', [node(6, 0, 0), node(7, 0, 0), node(8, 1, 0)], [
      [6, 8],
      [7, 8],
    ]);
    const overlap: TalentLayout = { trees: [shared], hero: [] };
    const picked = placeTrees(overlap, [pick(7, 70), pick(8, 80)], 'forever', SPACING, NODE).trees[0];
    expect(picked.nodes.map((placed) => placed.id)).toEqual([7, 8]);
    expect(ids(picked.edgesOn)).toEqual([[7, 8]]);
    expect(picked.edgesOff).toEqual([]);
    const unpicked = placeTrees(overlap, [], 'forever', SPACING, NODE).trees[0];
    expect(unpicked.nodes.map((placed) => placed.id)).toEqual([6, 8]);
  });
});
