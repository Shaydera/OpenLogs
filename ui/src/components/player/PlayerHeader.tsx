import { useRef } from 'react';
import type { PlayerDetail, PlayerOverview } from '../../api/types';
import { useFocusRequest } from '../../hooks/useFocusRequest';
import { classIcon } from '../../icons';
import { formatAmount, formatInteger } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { type PlayerView, useApp } from '../../store';
import { Facts } from '../detail/Facts';
import { GameIcon } from '../GameIcon';
import { classColor } from '../overview/players';

const VIEWS = [
  { view: 'overview', label: 'tabs.overview' },
  { view: 'damage', label: 'tabs.damageDone' },
  { view: 'healing', label: 'tabs.healing' },
] as const satisfies readonly { view: PlayerView; label: string }[];

export function PlayerHeader({ detail, view }: { detail: PlayerDetail | PlayerOverview; view: PlayerView }) {
  const titleRef = useRef<HTMLHeadingElement>(null);
  useFocusRequest('page', () => titleRef.current);
  const closeDetail = useApp((s) => s.closeDetail);
  const openPlayer = useApp((s) => s.openPlayer);
  const setPlayerView = useApp((s) => s.setPlayerView);
  const back = useApp((s) => s.back);
  // Opened on top of an enemy page: go back to it instead of closing every page.
  const nested = useApp((s) => s.details.length > 1);
  const player = detail.player;
  const name = player.name;
  const color = classColor(player.classToken);
  return (
    <section className="dhead">
      <button type="button" className="accent-link" onClick={() => void (nested ? back() : closeDetail())}>
        {t(nested ? 'detail.back' : 'player.back')}
      </button>
      {player.classId !== null && (
        <GameIcon name={name} icon={classIcon(player.classId)} large ring={`color-mix(in srgb, ${color} 50%, var(--bg))`} />
      )}
      <div className="dhead-id">
        <h1 ref={titleRef} tabIndex={-1} className="dhead-title" style={{ color }}>
          {name}
        </h1>
        <Facts
          items={[
            detail.specName,
            player.role ? t(`player.role.${player.role}`) : null,
            detail.itemLevel !== null ? (
              <>
                {t('player.itemLevelLabel')} <span className="num value-text">{formatInteger(detail.itemLevel)}</span>
              </>
            ) : null,
            detail.maxHp !== null ? (
              <>
                {t('player.maxHpLabel')} <span className="num value-text">{formatAmount(detail.maxHp)}</span>
              </>
            ) : null,
          ]}
        />
      </div>
      <div className="seg" role="group" aria-label={t('player.view')}>
        {VIEWS.map((option) => (
          <button
            key={option.view}
            type="button"
            className={option.view === view ? 'on' : undefined}
            aria-pressed={option.view === view}
            onClick={() => void setPlayerView(option.view)}
          >
            {t(option.label)}
          </button>
        ))}
      </div>
      <label className="dhead-switch">
        {t('player.switch')}
        <select className="dhead-select" value={player.actorId} onChange={(event) => void (view === 'overview' ? openPlayer(Number(event.target.value), 'overview') : openPlayer(Number(event.target.value)))}>
          {/* Players without a spec are only named on the page; the page's own player always stays selectable. */}
          {detail.roster
            .filter((entry) => entry.specId !== null || entry.actorId === player.actorId)
            .map((entry) => (
              <option key={entry.actorId} value={entry.actorId}>
                {entry.name}
              </option>
            ))}
        </select>
      </label>
    </section>
  );
}
