import type { PlayerOverview } from '../../../api/types';
import { t } from '../../../i18n/i18n';
import { pageScope, useApp } from '../../../store';
import { classColor } from '../../overview/players';
import { PlayerHeader } from '../PlayerHeader';
import { GearPanel } from './GearPanel';
import { OverviewBreakdowns } from './OverviewBreakdowns';
import { StatsStrip } from './StatsStrip';
import { TalentTrees } from './TalentTrees';

export function PlayerOverviewView({ overview }: { overview: PlayerOverview }) {
  const filters = useApp((s) => s.filters);
  const tab = useApp((s) => s.tab);
  const scope = pageScope(filters, tab === 'healing' ? 'healing' : 'damage');
  const narrowed = scope.target.length > 0 || scope.ability.length > 0;
  const { setup } = overview;
  const color = classColor(overview.player.classToken);
  return (
    <div className="player-page">
      <PlayerHeader detail={overview} view="overview" />
      {narrowed && <p className="muted po-note">{t('setup.filtersIgnored')}</p>}
      {setup.kind === 'unsupported' && <p className="muted po-note">{t('setup.unsupported')}</p>}
      {setup.kind === 'missing' && <p className="muted po-note">{t('setup.missing', { name: overview.player.name })}</p>}
      {setup.kind === 'logged' && (
        <>
          {setup.stats.length > 0 && <StatsStrip snapshot={setup.snapshot} stats={setup.stats} color={color} />}
          <div className="po-setup">
            <GearPanel gear={setup.gear} game={setup.game} />
            <TalentTrees talents={setup.talents} game={setup.game} layoutKey={setup.layoutKey} color={color} />
          </div>
        </>
      )}
      <OverviewBreakdowns overview={overview} />
    </div>
  );
}
