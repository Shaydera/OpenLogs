import type { TakenSpell } from '../../api/types';
import type { IconRef } from '../../icons';
import { formatAmount, formatShare } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { DotsTile, GameIcon } from '../GameIcon';
import { barWidth, hitIcon, hitName, reportSpellName, type SpellNames } from '../reports/reportData';

export interface SpellLine {
  name: string;
  /** `null` draws a "…" placeholder (unmatched support). */
  icon: IconRef | null;
  /** Negative for unmatched support. */
  amount: number;
}

export const takenLine =
  (spells: SpellNames) =>
  (row: TakenSpell): SpellLine => ({
    name: hitName(row, (id) => reportSpellName(spells, id)),
    icon: hitIcon(row),
    amount: row.amount,
  });

interface Props {
  lines: SpellLine[];
  label: string;
  empty: string;
  fillClass?: string;
  fillColor?: string;
  /** Adds a share column of this total. */
  total?: number;
  /** Lists this many lines, then the rest as one "{count} more abilities" line. */
  top?: number;
}

/** Icon, name over a bar, the amount. */
export function SpellList({ lines, label, empty, fillClass, fillColor, total, top = lines.length }: Props) {
  if (lines.length === 0) return <p className="muted pad">{empty}</p>;
  const shown = lines.slice(0, top);
  const rest = lines.slice(top);
  const largest = Math.max(1, ...shown.map((line) => Math.abs(line.amount)));
  const row = total === undefined ? 'lst-row' : 'lst-row lst-row-share';
  const share = (amount: number) => (total !== undefined && amount > 0 && total > 0 ? formatShare((amount / total) * 100) : '');
  const restAmount = rest.reduce((sum, line) => sum + line.amount, 0);
  return (
    <div role="table" aria-label={label}>
      {shown.map((line, index) => (
        // Rows can share a spell ID (an own and a pet row, melee and world damage).
        <div key={index} className={row} role="row">
          <span role="cell">{line.icon === null ? <DotsTile size={18} /> : <GameIcon name={line.name} icon={line.icon} size={18} />}</span>
          <span role="cell" className="lst-name">
            <span>{line.name}</span>
            <span className="bar bar-sm" aria-hidden="true">
              <span
                className={line.amount < 0 ? 'bar-fill-negative' : fillClass}
                style={{ width: barWidth((Math.abs(line.amount) / largest) * 100), background: line.amount < 0 ? undefined : fillColor }}
              />
            </span>
          </span>
          <span role="cell" className="num lst-amount">
            {formatAmount(line.amount)}
          </span>
          {total !== undefined && (
            <span role="cell" className="num lst-share">
              {share(line.amount)}
            </span>
          )}
        </div>
      ))}
      {rest.length > 0 && (
        <div className={`${row} lst-row-rest`} role="row">
          <span role="cell">
            <DotsTile size={18} />
          </span>
          <span role="cell" className="lst-name">
            {t('setup.moreAbilities', { count: rest.length })}
          </span>
          <span role="cell" className="num lst-amount">
            {formatAmount(restAmount)}
          </span>
          {total !== undefined && (
            <span role="cell" className="num lst-share">
              {share(restAmount)}
            </span>
          )}
        </div>
      )}
    </div>
  );
}
