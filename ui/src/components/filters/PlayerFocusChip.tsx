import { type CSSProperties, useId, useMemo, useRef } from 'react';
import type { FilterOption, PlayerRef } from '../../api/types';
import { classIcon } from '../../icons';
import { t } from '../../i18n/i18n';
import { focusedPlayer, useApp } from '../../store';
import { GameIcon, MonogramTile } from '../GameIcon';
import { classColor, playerIndex, sortedRoster } from '../overview/players';
import { PlayerIcon } from '../reports/PlayerName';
import { optionValue } from './labels';
import { PickerMenu, usePickerMenu } from './PickerMenu';
import { pickerSections, playerOptions } from './pickerModel';

const CHIP_ICON = 28;

export function PlayerFocusChip() {
  const overview = useApp((s) => s.overview);
  const focused = useApp(focusedPlayer);
  const focusPlayer = useApp((s) => s.focusPlayer);
  const { open, toggle, close, query, setQuery, root, button, menuId } = usePickerMenu();
  const captionId = useId();
  const roster = useMemo(() => (overview ? playerIndex(overview) : new Map<number, PlayerRef>()), [overview]);
  const options = useMemo(() => (overview ? playerOptions(sortedRoster(overview)) : []), [overview]);
  const sections = pickerSections(options, { roster, boss: '', playersByRole: true }, query);
  const found = focused === null ? undefined : roster.get(focused);
  // A switched pull has no overview while it loads; its focus still names the player shown before.
  const known = useRef<PlayerRef | undefined>(undefined);
  if (found) known.current = found;
  const player = found ?? (overview === null && known.current?.actorId === focused ? known.current : undefined);
  const name = player?.name ?? t('report.unknownPlayer');

  const pick = (next: number | null) => {
    void focusPlayer(next);
    close();
  };
  const playerOf = (option: FilterOption | undefined) => {
    const value = option && optionValue(option);
    return value?.kind === 'player' ? roster.get(value.actorId) : undefined;
  };
  const clear = () => {
    void focusPlayer(null);
    button.current?.focus();
  };

  return (
    <div ref={root} className="picker focus-lens" role="group" aria-labelledby={captionId}>
      <span id={captionId} className="cap">
        {t('focus.player')}
      </span>
      <span
        className={focused === null ? undefined : 'focus-chip'}
        style={player ? ({ '--chip': classColor(player.classToken) } as CSSProperties) : undefined}
      >
        {focused !== null && (
          // Mouse and touch may open the menu from the name too; the keyboard has the switch button.
          <span className="focus-chip-id" onClick={toggle}>
            {player?.classId != null ? (
              <GameIcon name={name} icon={classIcon(player.classId)} size={CHIP_ICON} />
            ) : (
              <MonogramTile name={name} size={CHIP_ICON} />
            )}
            <span className="focus-chip-name">{name}</span>
            {player?.specName && <span className="focus-chip-spec">{player.specName}</span>}
          </span>
        )}
        <button
          ref={button}
          type="button"
          className={focused === null ? 'focus-all' : 'focus-chip-btn'}
          aria-label={focused === null ? undefined : t('focus.switch')}
          title={focused === null ? undefined : t('focus.switch')}
          aria-expanded={open}
          aria-controls={open ? menuId : undefined}
          onClick={toggle}
        >
          {focused === null && t('focus.allPlayers')}
          <span className="focus-caret" aria-hidden="true">
            ▾
          </span>
        </button>
        {focused !== null && (
          <button type="button" className="focus-chip-btn focus-chip-clear" aria-label={t('focus.clear')} title={t('focus.clear')} onClick={clear}>
            ×
          </button>
        )}
      </span>
      {open && (
        <PickerMenu
          id={menuId}
          className="focus-pop"
          label={t('focus.player')}
          searchLabel={t('focus.find')}
          query={query}
          onQuery={setQuery}
          onSearchEnter={() => {
            const first = playerOf(sections[0]?.options[0]);
            if (first) pick(first.actorId);
          }}
          allLabel={t('focus.allPlayers')}
          onPickAll={() => pick(null)}
          sections={sections}
          renderOption={(option) => {
            const shown = playerOf(option);
            if (!shown) return null;
            return (
              <div className="picker-row">
                <button
                  type="button"
                  data-pick
                  className="picker-option"
                  aria-current={shown.actorId === focused || undefined}
                  onClick={() => pick(shown.actorId)}
                >
                  <PlayerIcon player={shown} />
                  <span className="picker-name" style={{ color: classColor(shown.classToken) }}>
                    {shown.name}
                  </span>
                  {shown.specName && <span className="picker-spec">{shown.specName}</span>}
                </button>
              </div>
            );
          }}
        />
      )}
    </div>
  );
}
