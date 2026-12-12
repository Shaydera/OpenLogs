import type { DataGame, TalentPick } from '../../../api/types';
import type { HeroChoice, LayoutNode, LayoutTree, TalentLayout } from '../../../gameData';

export interface PlacedNode {
  id: number;
  x: number;
  y: number;
  kind: LayoutNode['kind'];
  name: string;
  icon: string | null;
  rank: number;
  maxRank: number;
  chosen: boolean;
}

export interface PlacedTree {
  id: number;
  name: string;
  points: number;
  width: number;
  height: number;
  nodes: PlacedNode[];
  edgesOn: [PlacedNode, PlacedNode][];
  edgesOff: [PlacedNode, PlacedNode][];
}

type PicksByNode = Map<number, TalentPick[]>;

export const rankSum = (picks: TalentPick[]): number => picks.reduce((sum, picked) => sum + picked.rank, 0);

function drawnTrees(layout: TalentLayout, picks: PicksByNode, heroChoice: HeroChoice | undefined, game: DataGame): LayoutTree[] {
  if (game === 'forever') return layout.trees;
  const hero = layout.hero.find((tree) => tree.id === heroChoice?.tree) ?? layout.hero.find((tree) => tree.nodes.some((node) => picks.has(node.id)));
  const [first, ...rest] = layout.trees;
  return [...(first ? [first] : []), ...(hero ? [hero] : []), ...rest];
}

// Spec variants of one talent can share a position: the one with logged picks is drawn, else the first.
function visibleAt(tree: LayoutTree, picks: PicksByNode): Map<string, LayoutNode> {
  const byPosition = new Map<string, LayoutNode>();
  for (const node of tree.nodes) {
    const position = `${node.col},${node.row}`;
    const shown = byPosition.get(position);
    if (!shown || (!picks.has(shown.id) && picks.has(node.id))) byPosition.set(position, node);
  }
  return byPosition;
}

function placeNode(node: LayoutNode, picks: TalentPick[], spacing: number): PlacedNode {
  const last = picks.at(-1);
  const shown = node.entries.find((entry) => entry.id === last?.entry) ?? node.entries[0];
  const maxRank = node.kind === 'tiered' ? node.entries.reduce((sum, entry) => sum + entry.maxRank, 0) : shown.maxRank;
  return {
    id: node.id,
    x: node.col * spacing,
    y: node.row * spacing,
    kind: node.kind,
    name: shown.name,
    icon: shown.icon,
    rank: rankSum(picks),
    maxRank,
    chosen: picks.length > 0,
  };
}

function placeTree(tree: LayoutTree, picks: PicksByNode, spacing: number, nodeSize: number, placedPicks: Set<TalentPick>): PlacedTree {
  const byPosition = visibleAt(tree, picks);
  const placedAt = new Map<string, PlacedNode>();
  for (const [position, node] of byPosition) {
    const known = (picks.get(node.id) ?? []).filter((picked) => node.entries.some((entry) => entry.id === picked.entry));
    known.forEach((picked) => placedPicks.add(picked));
    placedAt.set(position, placeNode(node, known, spacing));
  }
  const nodes = [...placedAt.values()];
  const drawnFor = new Map(tree.nodes.map((node) => [node.id, placedAt.get(`${node.col},${node.row}`)]));
  const edgesOn: [PlacedNode, PlacedNode][] = [];
  const edgesOff: [PlacedNode, PlacedNode][] = [];
  const seen = new Set<string>();
  for (const [fromId, toId] of tree.edges) {
    const from = drawnFor.get(fromId);
    const to = drawnFor.get(toId);
    const key = `${from?.id}-${to?.id}`;
    if (!from || !to || from === to || seen.has(key)) continue;
    seen.add(key);
    (from.chosen && to.chosen ? edgesOn : edgesOff).push([from, to]);
  }
  return {
    id: tree.id,
    name: tree.name,
    points: nodes.reduce((sum, placed) => sum + placed.rank, 0),
    width: Math.max(0, ...nodes.map((placed) => placed.x)) + nodeSize,
    height: Math.max(0, ...nodes.map((placed) => placed.y)) + nodeSize,
    nodes,
    edgesOn,
    edgesOff,
  };
}

/**
 * The trees to draw, `spacing` px per grid step, and the picks they cannot show (a node or a side
 * the tree version lacks, a hero tree not drawn, a node drawn over by another) in logged order.
 * A pick on the hero choice node selects the hero tree to draw and is not a talent point.
 */
export function placeTrees(layout: TalentLayout, picks: TalentPick[], game: DataGame, spacing: number, nodeSize: number): { trees: PlacedTree[]; unknown: TalentPick[]; points: number } {
  const choiceOf = (picked: TalentPick) => layout.heroChoices?.find((choice) => choice.node === picked.node && choice.entry === picked.entry);
  const choicePicks = picks.filter((picked) => choiceOf(picked));
  const heroChoice = choicePicks.length > 0 ? choiceOf(choicePicks[0]) : undefined;
  const talentPicks = picks.filter((picked) => !choicePicks.includes(picked));
  const byNode: PicksByNode = new Map();
  for (const picked of talentPicks) byNode.set(picked.node, [...(byNode.get(picked.node) ?? []), picked]);
  const placedPicks = new Set<TalentPick>(choicePicks);
  const trees = drawnTrees(layout, byNode, heroChoice, game).map((tree) => placeTree(tree, byNode, spacing, nodeSize, placedPicks));
  return { trees, unknown: picks.filter((picked) => !placedPicks.has(picked)), points: rankSum(talentPicks) };
}
