import { type KeyboardEvent, useEffect, useRef, useState } from 'react';
import { useDismiss } from '../../hooks/useDismiss';
import { t } from '../../i18n/i18n';
import { pullSteps } from '../../pulls/groupPulls';
import { type OpenView, useApp } from '../../store';
import { PullSections } from '../PullList';
import type { Crumb, CrumbAction } from './crumbs';

interface Props {
  crumb: Crumb;
  shown: OpenView;
  onFollow: (action: CrumbAction) => void;
  /** Gets the button while it is the breadcrumb's current level. */
  currentRef: (element: HTMLElement | null) => void;
}

const MOVES: Record<string, (at: number, last: number) => number> = {
  ArrowDown: (at, last) => Math.min(at + 1, last),
  ArrowUp: (at) => Math.max(at - 1, 0),
  Home: () => 0,
  End: (_at, last) => last,
};

function Arrow({ d }: { d: string }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/**
 * The pull level of the breadcrumb as a menu of every pull of the log, grouped as on the pull list,
 * with ‹ › to the previous and next pull of the same list. A link level keeps its link beside the menu button.
 */
export function PullMenu({ crumb, shown, onFollow, currentRef }: Props) {
  const log = useApp((s) => s.log);
  const hideAborted = useApp((s) => s.hideAborted);
  const switchTo = useApp((s) => s.switchTo);
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLSpanElement>(null);
  const toggle = useRef<HTMLButtonElement | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const close = () => {
    setOpen(false);
    toggle.current?.focus();
  };
  useDismiss(root, open, { onDismiss: () => setOpen(false), onEscape: close });

  useEffect(() => {
    if (!open) return;
    const marked = list.current?.querySelector<HTMLElement>('[aria-current="true"]') ?? list.current?.querySelector<HTMLElement>('button');
    marked?.focus();
    marked?.scrollIntoView?.({ block: 'nearest' });
  }, [open]);

  if (!log) return null;
  const fight = shown.kind === 'fight' ? log.fights.find((row) => row.index === shown.fightIndex) : undefined;
  const steps = fight && fight.run === null ? pullSteps(log.fights, hideAborted, fight.index) : null;

  function choose(view: OpenView) {
    close();
    void switchTo(view);
  }

  /** Focus stays on the arrow for the next step, unless the step reaches the end of the list and disables it. */
  function step(fightIndex: number, direction: 'prev' | 'next') {
    if (pullSteps(log!.fights, hideAborted, fightIndex)[direction] === null) toggle.current?.focus();
    void switchTo({ kind: 'fight', fightIndex });
  }

  function moveFocus(event: KeyboardEvent) {
    const move = MOVES[event.key];
    if (!move || !list.current) return;
    const buttons = [...list.current.querySelectorAll<HTMLButtonElement>('button')];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    event.preventDefault();
    buttons[move(at, buttons.length - 1)]?.focus();
  }

  const label = t('pullMenu.open', { pull: crumb.label });
  const action = crumb.action;
  return (
    <span ref={root} className="crumb-pull">
      {steps && (
        <button type="button" className="crumb-step" aria-label={t('pullMenu.previous')} disabled={steps.prev === null} onClick={() => steps.prev !== null && step(steps.prev, 'prev')}>
          <Arrow d="M10 3L5 8l5 5" />
        </button>
      )}
      {action && (
        <button type="button" className="crumb-link" onClick={() => onFollow(action)}>
          {crumb.label}
        </button>
      )}
      <button
        ref={(element) => {
          toggle.current = element;
          if (crumb.current) currentRef(element);
        }}
        type="button"
        className={action ? 'crumb-menu crumb-menu-chevron' : 'crumb-menu'}
        aria-label={label}
        aria-haspopup="true"
        aria-expanded={open}
        aria-current={crumb.current ? 'page' : undefined}
        onClick={() => setOpen(!open)}
      >
        {!action && <span>{crumb.label}</span>}
        <Arrow d="M4 6l4 4 4-4" />
      </button>
      {steps && (
        <button type="button" className="crumb-step" aria-label={t('pullMenu.next')} disabled={steps.next === null} onClick={() => steps.next !== null && step(steps.next, 'next')}>
          <Arrow d="M6 3l5 5-5 5" />
        </button>
      )}
      {open && (
        <div ref={list} className="pull-menu" role="group" aria-label={t('pullMenu.title')} onKeyDown={moveFocus}>
          <PullSections
            fights={log.fights}
            hideAborted={hideAborted}
            shown={shown}
            foldCombat
            onOpen={(fightIndex) => choose({ kind: 'fight', fightIndex })}
            onOpenSet={(set) => choose({ kind: 'set', set })}
          />
        </div>
      )}
    </span>
  );
}
