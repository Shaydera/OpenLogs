import { useRef } from 'react';
import type { PlayerDetail, PlayerOverview } from '../../api/types';
import { useFocusRequest } from '../../hooks/useFocusRequest';
import { classIcon } from '../../icons';
import { formatAmount, formatInteger } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { Facts } from '../detail/Facts';
import { GameIcon } from '../GameIcon';
import { classColor } from '../overview/players';

export function PlayerHeader({ detail }: { detail: PlayerDetail | PlayerOverview }) {
  const titleRef = useRef<HTMLHeadingElement>(null);
  useFocusRequest('page', () => titleRef.current);
  const player = detail.player;
  const name = player.name;
  const color = classColor(player.classToken);
  return (
    <section className="dhead">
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
    </section>
  );
}
