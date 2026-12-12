import type { SetupSnapshot, SetupStat } from '../../../api/types';
import { formatClock, formatInteger } from '../../../i18n/format';
import { t } from '../../../i18n/i18n';

export function snapshotLabel(snapshot: SetupSnapshot): string {
  switch (snapshot.kind) {
    case 'pullStart':
      return t('setup.statsAtPull');
    case 'keyStart':
      return t('setup.statsAtKey');
    case 'before':
      return t('setup.statsBefore', { time: formatClock(snapshot.unixMs) });
  }
}

/** The logged values once when they agree, else each one ("1,302 / 1,288 / 1,302"). */
const statValue = (values: number[]) => (values.every((value) => value === values[0]) ? values.slice(0, 1) : values).map(formatInteger).join(' / ');

export function StatsStrip({ snapshot, stats, color }: { snapshot: SetupSnapshot; stats: SetupStat[]; color: string }) {
  const label = snapshotLabel(snapshot);
  return (
    <section className="po-stats" aria-label={label}>
      <div className="po-stats-head">
        <h2 className="cap po-stats-title">{label}</h2>
        <span className="po-stats-hint">{t('setup.statsHint')}</span>
      </div>
      <dl className="po-stats-strip">
        {stats.map((stat) => {
          const zero = stat.values.every((value) => value === 0);
          return (
            <div key={stat.key} className="po-stat">
              <dt>{t(`setup.stat.${stat.key}`)}</dt>
              <dd className={zero ? 'num po-stat-zero' : 'num'} style={stat.primary && !zero ? { color } : undefined}>
                {statValue(stat.values)}
              </dd>
            </div>
          );
        })}
      </dl>
    </section>
  );
}
