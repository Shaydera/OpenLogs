import { useId, useRef, useState } from 'react';
import type { Side } from '../../api/types';
import { useDismiss } from '../../hooks/useDismiss';
import { formatEventTimeTenths, formatOrdinal } from '../../i18n/format';
import { t } from '../../i18n/i18n';
import { effectiveView } from '../../reportViews';
import { cutoffOffered, type FightTab, useApp } from '../../store';
import { useDeathCutoffDraft } from './useDeathCutoffDraft';

function augCreditApplies(tab: FightTab, perspective: Side, inDetail: boolean): boolean {
  if (inDetail) return tab === 'damage' || tab === 'healing';
  if (tab === 'damage' || tab === 'healing') return perspective === 'friendly';
  // Damage taken by enemies is the raid's damage regrouped, so it moves with the credit.
  return tab === 'taken' && perspective === 'enemy';
}

function optionsTitle(augOff: boolean, includeOverkill: boolean): string {
  if (augOff) return t('options.titleAugOff');
  if (includeOverkill) return t('options.titleOverkill');
  return t('options.title');
}

function DeathCutoffInput() {
  const deathCutoff = useApp((s) => s.deathCutoff);
  const cutoffMs = useApp((s) => (s.overviewCutoff === s.deathCutoff ? (s.overview?.timeline.cutoffMs ?? null) : null));
  const { props: field } = useDeathCutoffDraft();
  const hint =
    deathCutoff !== null && cutoffMs !== null
      ? t('options.deathCutoffHint', { nth: formatOrdinal(deathCutoff), time: formatEventTimeTenths(cutoffMs) })
      : t('options.deathCutoffHintNoCut');
  return (
    <label className="options-row">
      <input
        type="number"
        className="options-number"
        aria-label={t('options.deathCutoff')}
        placeholder={t('options.deathCutoffOff')}
        {...field}
      />
      <span>
        {t('options.deathCutoff')}
        <span className="options-hint">{hint}</span>
      </span>
    </label>
  );
}

interface Option {
  label: string;
  checked: boolean;
  toggle: () => void;
  disabledBy?: string;
}

export function OptionsMenu() {
  const tab = useApp((s) => s.tab);
  const perspective = useApp((s) => s.scope.perspective);
  const inDetail = useApp((s) => s.details.length > 0);
  const attribution = useApp((s) => s.attribution);
  const setAttribution = useApp((s) => s.setAttribution);
  const includeOverkill = useApp((s) => s.includeOverkill);
  const setIncludeOverkill = useApp((s) => s.setIncludeOverkill);
  const liveRefresh = useApp((s) => s.liveRefresh);
  const canFollow = useApp((s) => s.canFollow);
  const setLiveRefresh = useApp((s) => s.setLiveRefresh);
  const showAugDelta = useApp((s) => s.showAugDelta);
  const setShowAugDelta = useApp((s) => s.setShowAugDelta);
  const colorByTarget = useApp((s) => s.colorByTarget);
  const setColorByTarget = useApp((s) => s.setColorByTarget);
  const hideProcs = useApp((s) => s.hideProcs);
  const setHideProcs = useApp((s) => s.setHideProcs);
  const withCutoff = useApp(cutoffOffered);
  const view = useApp((s) => effectiveView(s.tab, s.details.length > 0, s.reportView));
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const menuId = useId();
  const augApplies = augCreditApplies(tab, perspective, inDetail);
  const metricTab = tab === 'damage' || tab === 'healing';
  const augOff = attribution !== 'reattributed';
  const changed = augOff || includeOverkill;
  const title = optionsTitle(augOff, includeOverkill);
  const table: Option[] = [];
  if (metricTab && view === 'table') {
    table.push({ label: t('options.augDelta'), checked: showAugDelta, toggle: () => setShowAugDelta(!showAugDelta) });
    table.push({ label: t('options.colorByTarget'), checked: colorByTarget, toggle: () => setColorByTarget(!colorByTarget) });
  }
  const casts: Option[] = [];
  if (tab === 'casts') {
    const disabledBy = perspective === 'enemy' ? t('options.procsOnlyPlayers') : undefined;
    casts.push({ label: t('options.hideProcs'), checked: hideProcs, toggle: () => void setHideProcs(!hideProcs), disabledBy });
  }
  const sections = [
    { title: t('options.table'), options: table },
    { title: t('options.casts'), options: casts },
  ].filter((section) => section.options.length > 0);
  const close = () => {
    // A field unmounted while focused never blurs, and its blur commits what was typed.
    const focused = document.activeElement;
    if (focused instanceof HTMLElement && pop.current?.contains(focused)) focused.blur();
    setOpen(false);
  };
  useDismiss(root, open, {
    onDismiss: close,
    onEscape: () => {
      close();
      button.current?.focus();
    },
  });

  return (
    <div ref={root} className="options">
      <button ref={button} type="button" className="dd options-btn" aria-label={title} title={title} aria-expanded={open} aria-controls={open ? menuId : undefined} onClick={() => (open ? close() : setOpen(true))}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></svg>
        {t('options.label')}
        {changed && <span className="options-dot" aria-hidden="true" />}
      </button>
      {open && (
        <div ref={pop} id={menuId} className="options-pop" role="dialog" aria-label={t('options.label')}>
          <h3 className="cap options-head">{t('options.thisPull')}</h3>
          <label className="options-row" title={augApplies ? undefined : t('options.augOnlyMetric')}>
            <input type="checkbox" checked={attribution === 'reattributed'} disabled={!augApplies} onChange={() => void setAttribution(attribution === 'reattributed' ? 'augmented' : 'reattributed')} />
            <span>
              {t('options.augCredit')}
              <span className="options-hint">{t('options.augCreditHint')}</span>
            </span>
          </label>
          {withCutoff && <DeathCutoffInput />}
          <h3 className="cap options-head options-split">{t('options.allLogs')}</h3>
          <label className="options-row">
            <input type="checkbox" checked={includeOverkill} onChange={() => void setIncludeOverkill(!includeOverkill)} />
            <span>
              {t('options.overkill')}
              <span className="options-hint">{t('options.overkillHint')}</span>
            </span>
          </label>
          <label className="options-row" title={canFollow ? undefined : t('options.liveRefreshUnavailable')}>
            <input type="checkbox" checked={liveRefresh} disabled={!canFollow} onChange={() => setLiveRefresh(!liveRefresh)} />
            <span>
              {t('options.liveRefresh')}
              <span className="options-hint">{t('options.liveRefreshHint')}</span>
            </span>
          </label>
          {sections.map((section) => (
            <section key={section.title} aria-label={section.title}>
              <h3 className="cap options-head options-split">{section.title}</h3>
              {section.options.map((o) => (
                <label key={o.label} className="options-row" title={o.disabledBy}>
                  <input type="checkbox" checked={o.checked} disabled={o.disabledBy !== undefined} onChange={o.toggle} />
                  <span>{o.label}</span>
                </label>
              ))}
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
