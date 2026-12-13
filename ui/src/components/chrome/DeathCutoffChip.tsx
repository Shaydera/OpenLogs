import { formatEventTimeTenths, formatInteger, formatOrdinal, ordinalAround } from '../../i18n/format';
import { type MessageKey, t, tAround } from '../../i18n/i18n';
import { cutoffOffered, useApp } from '../../store';
import { useDeathCutoffDraft } from './useDeathCutoffDraft';

function SkullIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 3a8 8 0 0 0-8 8c0 2.6 1.2 4.2 3 5.3V19a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-2.7c1.8-1.1 3-2.7 3-5.3a8 8 0 0 0-8-8z" />
      <circle cx="9" cy="11.5" r="1.3" />
      <circle cx="15" cy="11.5" r="1.3" />
      <path d="M10.5 20v-2M13.5 20v-2" />
    </svg>
  );
}

function Chevron({ up }: { up: boolean }) {
  return (
    <svg width="8" height="5" viewBox="0 0 8 5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={up ? 'M1 4l3-3 3 3' : 'M1 1l3 3 3-3'} />
    </svg>
  );
}

function typedOrdinalAround(text: string): [string, string] {
  const n = Number(text);
  return text.trim() !== '' && Number.isInteger(n) && n >= 0 ? ordinalAround(n) : ['', ''];
}

export function DeathCutoffChip() {
  const deathCutoff = useApp((s) => s.deathCutoff);
  const offered = useApp(cutoffOffered);
  const inSet = useApp((s) => s.view.kind === 'set');
  const loaded = useApp((s) => s.overviewCutoff === s.deathCutoff);
  const cutoffMs = useApp((s) => s.overview?.timeline.cutoffMs ?? null);
  const deaths = useApp((s) => s.overview?.timeline.markers.deaths.length ?? 0);
  const setPulls = useApp((s) => s.setPulls);
  const setDeathCutoff = useApp((s) => s.setDeathCutoff);
  const { props: field, stepper } = useDeathCutoffDraft();
  if (deathCutoff === null || !offered) return null;
  const cutPulls = setPulls?.filter((p) => p.cutoffMs !== null).length ?? 0;
  const label: MessageKey = inSet
    ? 'cutoff.setUntil'
    : !loaded || cutoffMs !== null
      ? 'cutoff.until'
      : deaths >= deathCutoff
        ? 'cutoff.nothingCut'
        : 'cutoff.notReached';
  const detail = inSet
    ? loaded && t('cutoff.setCut', { cut: formatInteger(cutPulls), count: formatInteger(setPulls?.length ?? 0) })
    : loaded && cutoffMs !== null && formatEventTimeTenths(cutoffMs);
  const [before, after] = tAround(label, 'nth');
  const [beforeNumber, afterNumber] = typedOrdinalAround(field.value);
  // One tree for every state, so the field keeps its focus while the cut pull reloads.
  return (
    <span className="death-chip">
      <SkullIcon />
      <span>
        {before}
        {beforeNumber}
        <span className="death-chip-field">
          <input
            type="number"
            className="death-chip-number"
            aria-label={t('options.deathCutoff')}
            style={{ width: `${Math.max(field.value.length, 1)}ch` }}
            {...field}
          />
          <span className="death-chip-step">
            {([1, -1] as const).map((delta) => (
              <button
                key={delta}
                type="button"
                tabIndex={-1}
                aria-label={t(delta > 0 ? 'cutoff.later' : 'cutoff.earlier')}
                disabled={!stepper.canStep(delta)}
                // Keeps the focus in the field, which would otherwise apply its draft on blur.
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => stepper.stepBy(delta)}
              >
                <Chevron up={delta > 0} />
              </button>
            ))}
          </span>
        </span>
        {afterNumber}
        {after}
      </span>
      {detail && <span className="death-chip-time">{detail}</span>}
      <button type="button" className="death-chip-clear" aria-label={t('cutoff.clear')} onClick={() => void setDeathCutoff(null)}>
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
          <path d="M2 2l6 6M8 2l-6 6" />
        </svg>
      </button>
    </span>
  );
}

/** One compared pull: its number, where its death cut it (`null`: nothing cut) and how many players died in it. */
export interface ComparedCut {
  n: number;
  cutoffMs: number | null;
  deaths: number;
}

/** The death cutoff of a pull comparison, read-only: each pull ends at its own death; `pulls` is empty until both are loaded. */
export function ComparisonCutoffChip({ pulls }: { pulls: ComparedCut[] }) {
  const deathCutoff = useApp((s) => (cutoffOffered(s) ? s.deathCutoff : null));
  if (deathCutoff === null) return null;
  const cuts = pulls.map(({ n, cutoffMs, deaths }) =>
    cutoffMs !== null ? t('compare.cutAt', { n, time: formatEventTimeTenths(cutoffMs) }) : t(deaths >= deathCutoff ? 'compare.cutNothing' : 'compare.cutNotReached', { n }),
  );
  return (
    <span className="death-chip death-chip-static">
      <SkullIcon />
      <span>{t('cutoff.until', { nth: formatOrdinal(deathCutoff) })}</span>
      {cuts.length > 0 && <span className="death-chip-time">{cuts.join(' · ')}</span>}
    </span>
  );
}
