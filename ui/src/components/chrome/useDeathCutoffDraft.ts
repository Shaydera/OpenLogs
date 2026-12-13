import { type ChangeEvent, type KeyboardEvent, type WheelEvent, useEffect, useRef, useState } from 'react';
import { useApp, type View } from '../../store';

const MAX_DEATH_CUTOFF = 999;
const LIVE_APPLY_DELAY_MS = 400;

function parseDeathCutoff(text: string): number | null {
  const n = Number(text);
  return text.trim() !== '' && Number.isInteger(n) && n >= 1 && n <= MAX_DEATH_CUTOFF ? n : null;
}

const asDraft = (deathCutoff: number | null) => (deathCutoff === null ? '' : String(deathCutoff));

function applyDeathCutoff(next: number | null) {
  const { deathCutoff, setDeathCutoff } = useApp.getState();
  if (next !== deathCutoff) void setDeathCutoff(next);
}

interface PendingApply {
  timer: number;
  next: number;
  view: View;
}

/**
 * The props of a death cutoff field and a stepper for it. A valid number applies shortly after typing;
 * Enter and leaving the field apply what is typed, an empty or invalid field turning the cutoff off;
 * Escape keeps the applied cutoff. A step applies at once, from what is typed or else the applied cutoff.
 */
export function useDeathCutoffDraft() {
  const deathCutoff = useApp((s) => s.deathCutoff);
  const loading = useApp((s) => s.fightLoading);
  const [draft, setDraft] = useState(asDraft(deathCutoff));
  const pending = useRef<PendingApply | null>(null);
  const cancelled = useRef(false);
  useEffect(() => setDraft(asDraft(deathCutoff)), [deathCutoff]);
  // A field removed by a closing menu gets no blur, so what it was about to apply applies now.
  useEffect(() => () => applyPending(), []);

  function dropPending() {
    if (pending.current) window.clearTimeout(pending.current.timer);
    pending.current = null;
  }
  function applyPending() {
    const typed = pending.current;
    dropPending();
    if (typed && useApp.getState().view === typed.view) applyDeathCutoff(typed.next);
  }
  function apply(next: number | null) {
    dropPending();
    applyDeathCutoff(next);
  }
  const commit = () => {
    // Escape blurs the field, and that blur must not apply the draft it discarded.
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    const next = parseDeathCutoff(draft);
    setDraft(asDraft(next));
    apply(next);
  };
  const typed = Number(draft);
  const stepFrom = draft.trim() !== '' && Number.isInteger(typed) ? typed : deathCutoff;
  const stepTo = (delta: number) => (stepFrom === null ? null : Math.min(MAX_DEATH_CUTOFF, Math.max(1, stepFrom + delta)));
  const stepper = {
    canStep: (delta: number) => !loading && stepFrom !== null && stepTo(delta) !== stepFrom,
    stepBy: (delta: number) => {
      const next = stepTo(delta);
      if (next === null) return;
      setDraft(asDraft(next));
      apply(next);
    },
  };
  const props = {
    value: draft,
    min: 1,
    max: MAX_DEATH_CUTOFF,
    step: 1,
    disabled: loading,
    onChange: (event: ChangeEvent<HTMLInputElement>) => {
      const text = event.target.value;
      setDraft(text);
      dropPending();
      const next = parseDeathCutoff(text);
      if (next !== null) pending.current = { timer: window.setTimeout(applyPending, LIVE_APPLY_DELAY_MS), next, view: useApp.getState().view };
    },
    onBlur: commit,
    // Chromium steps a focused number field under the wheel, which would change the cutoff while scrolling.
    onWheel: (event: WheelEvent<HTMLInputElement>) => event.currentTarget.blur(),
    onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
      if (event.key === 'Enter') commit();
      if (event.key !== 'Escape') return;
      dropPending();
      cancelled.current = true;
      setDraft(asDraft(deathCutoff));
      event.currentTarget.blur();
    },
  };
  return { props, stepper };
}
