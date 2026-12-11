import type { PlayerOverview } from '../../../api/types';
import { PlayerHeader } from '../PlayerHeader';

export function PlayerOverviewView({ overview }: { overview: PlayerOverview }) {
  return (
    <div className="player-page">
      <PlayerHeader detail={overview} view="overview" />
    </div>
  );
}
