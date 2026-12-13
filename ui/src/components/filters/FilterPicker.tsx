import { useEffect, useMemo, useState } from 'react';
import type { Dimension, FilterOption, PlayerRef } from '../../api/types';
import { t } from '../../i18n/i18n';
import { spellIcon } from '../../icons';
import { useApp } from '../../store';
import { GameIcon } from '../GameIcon';
import { classColor, playerIndex } from '../overview/players';
import { PlayerIcon } from '../reports/PlayerName';
import { rosterIndex } from '../reports/reportData';
import { type ScopeValue, optionLabel, optionValue } from './labels';
import { PickerMenu, usePickerMenu } from './PickerMenu';
import { pickerSections, selectionLabel } from './pickerModel';

const INSTANCE_CHIPS = 24;

interface Props {
  dimension: Dimension;
  caption: string;
  allLabel: string;
  value: ScopeValue | null;
  playersByRole?: boolean;
  large?: boolean;
}

export function FilterPicker({ dimension, caption, allLabel, value, playersByRole = true, large }: Props) {
  const loadOptions = useApp((s) => s.filterOptions);
  const select = useApp((s) => s.select);
  const overview = useApp((s) => s.overview);
  const breakdownRoster = useApp((s) => s.breakdown?.roster);
  const boss = useApp((s) => {
    const view = s.view;
    if (view.kind === 'set') return s.log?.fights.find((f) => f.encounterId === view.set.encounterId)?.name ?? '';
    return view.kind === 'fight' ? (s.log?.fights.find((f) => f.index === view.fightIndex)?.name ?? '') : '';
  });
  const inSet = useApp((s) => s.view.kind === 'set');
  const [options, setOptions] = useState<FilterOption[]>([]);
  const [expanded, setExpanded] = useState<string | null>(null);
  const { open, toggle, close, query, setQuery, root, button, menuId } = usePickerMenu(() => setExpanded(null));
  const roster = useMemo(
    () => new Map([...(overview ? playerIndex(overview) : []), ...rosterIndex(breakdownRoster ?? [])]),
    [overview, breakdownRoster],
  );

  useEffect(() => {
    // A closed set picker keeps the list it was picked from for its label: a new one reads every pull.
    if (!open && (!value || inSet)) return;
    let live = true;
    void loadOptions(dimension, () => live).then((list) => live && setOptions(list));
    return () => {
      live = false;
    };
  }, [open, value, inSet, dimension, loadOptions]);

  const pick = (next: ScopeValue | null) => {
    void select(dimension, next);
    close();
  };
  const sections = pickerSections(options, { roster, boss, playersByRole }, query);
  const current = value ? selectionLabel(value, options, roster) : allLabel;

  function pickFirst() {
    const first = sections[0]?.options[0];
    if (!first) return;
    const spellId = /^[0-9]+$/.test(query.trim()) ? Number(query.trim()) : null;
    const isVariant = spellId !== null && first.primarySpell !== spellId && first.variants.some((v) => v.spellId === spellId);
    pick(isVariant ? { kind: 'id', spellId } : optionValue(first));
  }

  return (
    <div ref={root} className="picker">
      <button
        ref={button}
        type="button"
        className={['dd', large && 'dd-large', value && 'dd-set'].filter(Boolean).join(' ')}
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        onClick={toggle}
      >
        <span className="dd-caption">{caption}</span>
        <span className="dd-value">{current}</span>
      </button>
      {value && (
        <button type="button" className="dd-clear" aria-label={t('picker.clear', { caption })} onClick={() => pick(null)}>
          ×
        </button>
      )}
      {open && (
        <PickerMenu
          id={menuId}
          label={caption}
          searchLabel={t('picker.search')}
          query={query}
          onQuery={setQuery}
          onSearchEnter={pickFirst}
          allLabel={allLabel}
          onPickAll={() => pick(null)}
          sections={sections}
          renderOption={(option) => {
            const id = JSON.stringify(option.value);
            return (
              <PickerOption
                option={option}
                expanded={expanded === id}
                onToggle={() => setExpanded(expanded === id ? null : id)}
                onPick={pick}
                roster={roster}
              />
            );
          }}
        />
      )}
    </div>
  );
}

function PickerOption(props: {
  option: FilterOption;
  expanded: boolean;
  onToggle: () => void;
  onPick: (value: ScopeValue) => void;
  roster: Map<number, PlayerRef>;
}) {
  const { option, expanded, onToggle, onPick, roster } = props;
  const [allChips, setAllChips] = useState(false);
  const value = optionValue(option);
  const label = optionLabel(option);
  const player = value.kind === 'player' ? roster.get(value.actorId) : undefined;
  const others = option.variants.filter((v) => v.spellId !== option.primarySpell);
  const instances = option.instances.length > 1 ? option.instances : [];
  const chips = allChips ? instances : instances.slice(0, INSTANCE_CHIPS);
  const childCount = option.pets.length + instances.length + others.length;
  const id = option.npcId ?? option.primarySpell;
  return (
    <div className="picker-item">
      <div className="picker-row">
        <button type="button" data-pick className="picker-option" onClick={() => onPick(value)}>
          {player ? (
            <PlayerIcon player={player} />
          ) : option.primarySpell !== null ? (
            <GameIcon name={label} icon={spellIcon(option.primarySpell)} />
          ) : null}
          <span className="picker-name" style={player ? { color: classColor(player.classToken) } : undefined}>
            {label}
          </span>
          {id !== null && <span className="num picker-id">{id}</span>}
        </button>
        {childCount > 0 && (
          <button
            type="button"
            className="picker-expand"
            aria-expanded={expanded}
            aria-label={t(option.value.kind === 'ability' ? 'picker.moreIds' : 'picker.moreUnits', { count: childCount, name: label })}
            onClick={onToggle}
          >
            {expanded ? '▾' : '▸'}
          </button>
        )}
      </div>
      {expanded && (
        <div className="picker-children">
          {option.pets.map((pet) => (
            <button
              key={pet}
              type="button"
              data-pick
              className="picker-option"
              onClick={() => value.kind === 'player' && onPick({ kind: 'pet', owner: value.actorId, name: pet })}
            >
              <span className="picker-name">{pet}</span>
            </button>
          ))}
          {chips.map((instance) => (
            <button
              key={instance.actorId}
              type="button"
              data-pick
              className="picker-chip num"
              onClick={() => onPick({ kind: 'instance', actorId: instance.actorId })}
            >
              {t('scope.instanceNumber', { number: instance.number })}
            </button>
          ))}
          {chips.length < instances.length && (
            <button type="button" className="picker-chip num" onClick={(e) => {
                e.currentTarget.closest<HTMLElement>('[role="dialog"]')?.focus();
                setAllChips(true);
              }}>
              {t('picker.moreChips', { count: instances.length - chips.length })}
            </button>
          )}
          {others.map((v) => (
            <button key={v.spellId} type="button" data-pick className="picker-option" onClick={() => onPick({ kind: 'id', spellId: v.spellId })}>
              <span className="picker-name">{variantUsage(v)}</span>
              <span className="num picker-id">{v.spellId}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function variantUsage(v: FilterOption['variants'][number]): string {
  const parts: string[] = [];
  if (v.casts) parts.push(t('picker.casts', { count: v.casts }));
  if (v.hits) parts.push(t('picker.hits', { count: v.hits }));
  if (v.heals) parts.push(t('picker.heals', { count: v.heals }));
  if (v.auras) parts.push(t('picker.auras', { count: v.auras }));
  return parts.join(' · ') || t('picker.unused');
}
