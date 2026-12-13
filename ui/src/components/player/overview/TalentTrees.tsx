import { type CSSProperties, useId, useRef, useState } from 'react';
import type { DataGame, TalentPick } from '../../../api/types';
import { talentLayouts } from '../../../gameData';
import { useDismiss } from '../../../hooks/useDismiss';
import { specIcon } from '../../../icons';
import { formatInteger } from '../../../i18n/format';
import { type MessageKey, t } from '../../../i18n/i18n';
import { GameIcon, MonogramTile } from '../../GameIcon';
import { type PlacedNode, type PlacedTree, placeTrees, rankSum } from './talentModel';
import { useGameTable } from './useGameTable';

const GRIDS: Record<DataGame, { spacing: number; node: number }> = {
  retail: { spacing: 44, node: 34 },
  forever: { spacing: 54, node: 40 },
};

const ARROW_GAP = 2;

interface Frame {
  width: number;
  height: number;
}

interface Props {
  talents: TalentPick[];
  game: DataGame;
  layoutKey: number | null;
  color: string;
}

export function TalentTrees({ talents, game, layoutKey, color }: Props) {
  const layouts = useGameTable(talentLayouts, game);
  const grid = GRIDS[game];
  const layout = layoutKey === null ? null : layouts?.[String(layoutKey)];
  const loading = layoutKey !== null && layouts === undefined;
  const placed = loading ? null : layout ? placeTrees(layout, talents, game, grid.spacing, grid.node) : { trees: [], unknown: talents, points: rankSum(talents) };
  const trees = placed?.trees ?? [];
  return (
    <section className={`panel po-talents po-talents-${game}`} aria-labelledby="po-talents-title" style={{ '--po-class': color } as CSSProperties}>
      <div className="panel-head panel-head-tight panel-head-baseline po-talents-head">
        <h2 id="po-talents-title" className="h2">
          {t('setup.talents')}
        </h2>
        {game === 'forever' && trees.length > 0 && <span className="num po-talents-split">{trees.map((tree) => formatInteger(tree.points)).join(' / ')}</span>}
        {placed && <span className="panel-hint">{t('setup.talentPoints', { points: formatInteger(placed.points) })}</span>}
        {game === 'retail' && trees.length > 0 && <Legend />}
      </div>
      {trees.length > 0 && <TreeRow trees={trees} game={game} nodeSize={grid.node} />}
      {placed && placed.unknown.length > 0 && <UnknownTalents picks={placed.unknown} title={layouts === null ? 'setup.noTrees' : 'setup.talentsUnknown'} />}
    </section>
  );
}

function Legend() {
  return (
    <span className="po-legend">
      <span className="po-legend-item">
        <span className="po-legend-mark po-legend-on" aria-hidden="true" />
        {t('setup.talentChosen')}
      </span>
      <span className="po-legend-item">
        <span className="po-legend-mark" aria-hidden="true" />
        {t('setup.talentNotChosen')}
      </span>
      <span className="po-legend-item">
        <span className="po-legend-mark po-legend-choice" aria-hidden="true" />
        {t('setup.talentChoice')}
      </span>
    </span>
  );
}

function TreeRow({ trees, game, nodeSize }: { trees: PlacedTree[]; game: DataGame; nodeSize: number }) {
  const [open, setOpen] = useState<number | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const close = () => setOpen(null);
  useDismiss(root, open !== null, { onDismiss: close, onEscape: close });
  const shared: Frame = { width: Math.max(...trees.map((tree) => tree.width)), height: Math.max(...trees.map((tree) => tree.height)) };
  return (
    <div ref={root} className="po-trees">
      {trees.map((tree, index) => (
        <Tree
          key={index}
          tree={tree}
          frame={game === 'forever' ? shared : tree}
          game={game}
          nodeSize={nodeSize}
          open={open}
          onToggle={(id) => setOpen((current) => (current === id ? null : id))}
        />
      ))}
    </div>
  );
}

interface TreeProps {
  tree: PlacedTree;
  frame: Frame;
  game: DataGame;
  nodeSize: number;
  open: number | null;
  onToggle: (id: number) => void;
}

const share = (value: number, of: number) => `${(value / of) * 100}%`;

function Tree({ tree, frame, game, nodeSize, open, onToggle }: TreeProps) {
  const id = useId().replace(/[^\w-]/g, '');
  const tipId = `${id}-tip`;
  const arrowId = `${id}-arrow`;
  const openNode = tree.nodes.find((node) => node.id === open);
  const center = (node: PlacedNode) => [node.x + nodeSize / 2, node.y + nodeSize / 2];
  const line = ([from, to]: [PlacedNode, PlacedNode]) => `M${center(from).join(',')} L${center(to).join(',')}`;
  return (
    <div className="po-tree" style={{ flexBasis: frame.width }}>
      <div className="po-tree-head">
        <h3 className="po-tree-name">{tree.name}</h3>
        <span className="num po-tree-points">{formatInteger(tree.points)}</span>
      </div>
      <div className="po-tree-grid" style={{ aspectRatio: `${frame.width} / ${frame.height}` }}>
        <svg className="po-tree-edges" viewBox={`0 0 ${frame.width} ${frame.height}`} aria-hidden="true">
          {game === 'forever' ? (
            <>
              <defs>
                <marker id={arrowId} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto">
                  <path d="M0 0 L8 4 L0 8 Z" className="po-arrow-head" />
                </marker>
              </defs>
              {[...tree.edgesOn, ...tree.edgesOff].map((edge) => (
                <path key={`${edge[0].id}-${edge[1].id}`} className="po-arrow" d={arrow(edge, nodeSize)} markerEnd={`url(#${arrowId})`} />
              ))}
            </>
          ) : (
            <>
              <path className="po-edge" d={tree.edgesOff.map(line).join(' ')} />
              <path className="po-edge po-edge-on" d={tree.edgesOn.map(line).join(' ')} />
            </>
          )}
        </svg>
        {tree.nodes.map((node) => (
          <TalentNode key={node.id} node={node} frame={frame} game={game} nodeSize={nodeSize} open={node.id === open} tipId={tipId} onToggle={onToggle} />
        ))}
        {openNode && <TalentTip id={tipId} node={openNode} tree={tree} frame={frame} game={game} nodeSize={nodeSize} />}
      </div>
    </div>
  );
}

function arrow([from, to]: [PlacedNode, PlacedNode], nodeSize: number): string {
  const half = nodeSize / 2;
  if (from.x === to.x) {
    const down = to.y > from.y;
    return `M${from.x + half},${down ? from.y + nodeSize : from.y} L${to.x + half},${down ? to.y - ARROW_GAP : to.y + nodeSize + ARROW_GAP}`;
  }
  const right = to.x > from.x;
  const startX = right ? from.x + nodeSize : from.x;
  if (from.y === to.y) return `M${startX},${from.y + half} L${right ? to.x - ARROW_GAP : to.x + nodeSize + ARROW_GAP},${to.y + half}`;
  const down = to.y > from.y;
  return `M${startX},${from.y + half} L${to.x + half},${from.y + half} L${to.x + half},${down ? to.y - ARROW_GAP : to.y + nodeSize + ARROW_GAP}`;
}

interface NodeProps {
  node: PlacedNode;
  frame: Frame;
  game: DataGame;
  nodeSize: number;
  open: boolean;
  tipId: string;
  onToggle: (id: number) => void;
}

function TalentNode({ node, frame, game, nodeSize, open, tipId, onToggle }: NodeProps) {
  const classes = [
    'po-node',
    node.chosen && 'po-node-on',
    node.chosen && node.rank >= node.maxRank && 'po-node-full',
    node.kind === 'choice' && 'po-node-choice',
    open && 'po-node-open',
  ].filter(Boolean);
  const style = { left: share(node.x, frame.width), top: share(node.y, frame.height), width: share(nodeSize, frame.width), height: share(nodeSize, frame.height) };
  return (
    <button
      type="button"
      className={classes.join(' ')}
      style={style}
      aria-label={node.name}
      aria-expanded={open}
      aria-describedby={open ? tipId : undefined}
      onClick={() => onToggle(node.id)}
    >
      <span className="po-node-face">{node.icon ? <GameIcon icon={specIcon(node.icon)} name={node.name} /> : <MonogramTile name={node.name} />}</span>
      {(game === 'forever' || node.maxRank > 1) && (
        <span className="num po-node-rank">
          {node.rank}/{node.maxRank}
        </span>
      )}
    </button>
  );
}

function stateLine(node: PlacedNode, game: DataGame): string {
  if (!node.chosen) return t('setup.talentNotChosen');
  if (game === 'retail') return t('setup.talentChosenInPull');
  return node.rank >= node.maxRank ? t('setup.talentFullRank') : t('setup.talentPartRank');
}

interface TipProps {
  id: string;
  node: PlacedNode;
  tree: PlacedTree;
  frame: Frame;
  game: DataGame;
  nodeSize: number;
}

const TIP_GAP = 12;

function TalentTip({ id, node, tree, frame, game, nodeSize }: TipProps) {
  const opensRight = node.x + nodeSize / 2 <= frame.width / 2;
  const side = opensRight ? { left: share(node.x + nodeSize + TIP_GAP, frame.width) } : { right: share(frame.width - node.x + TIP_GAP, frame.width) };
  return (
    <div role="tooltip" id={id} className="po-talent-tip" style={{ ...side, top: share(node.y, frame.height) }}>
      <span className="po-talent-tip-name">{node.name}</span>
      <span className="po-talent-tip-sub">{t('setup.talentRank', { tree: tree.name, rank: node.rank, max: node.maxRank })}</span>
      {node.kind === 'choice' && <span className="po-talent-tip-sub">{t('setup.talentChoice')}</span>}
      <span className={node.chosen ? 'po-talent-tip-on' : 'po-talent-tip-sub'}>{stateLine(node, game)}</span>
    </div>
  );
}

function UnknownTalents({ picks, title }: { picks: TalentPick[]; title: MessageKey }) {
  const nodes = [...new Set(picks.map((picked) => picked.node))];
  return (
    <section className="po-talents-unknown" aria-labelledby="po-talents-unknown-title">
      <h3 id="po-talents-unknown-title" className="cap po-talents-unknown-title">
        {t(title)}
      </h3>
      <ul className="po-talents-unknown-list">
        {nodes.map((id) => (
          <li key={id} className="num">
            {id}
          </li>
        ))}
      </ul>
    </section>
  );
}
