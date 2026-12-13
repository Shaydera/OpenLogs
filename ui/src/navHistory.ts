import { type Nav, navOf, useApp } from './store';

const sameNav = (a: Nav, b: Nav) => JSON.stringify(a) === JSON.stringify(b);
const samePage = (a: Nav, b: Nav) => sameNav({ ...a, reportView: b.reportView, deathCutoff: b.deathCutoff }, b);

/** Steps saved before the focus joined the history have no `focus` and are ignored. */
const isNav = (value: unknown): value is Nav =>
  typeof value === 'object' && value !== null && 'view' in value && 'tab' in value && 'details' in value && 'focus' in value;

/** The empty start page before any log is open is no step worth going back to. */
const isEmptyStart = (nav: Nav) => nav.logId === null && nav.view.kind === 'start';

/**
 * Mirrors every page change into the window's history, so the browser's and the mouse's back and
 * forward move between the pages shown. Returns the function that stops following.
 */
export function startNavHistory(store = useApp, win: Window = window): () => void {
  let written = navOf(store.getState());
  // The page shown when a step was popped: changes before the restore shows the popped page are no new step.
  let leaving: Nav | null = null;
  win.history.replaceState(written, '');

  const unsubscribe = store.subscribe((state) => {
    const nav = navOf(state);
    if (state.navReplace || isEmptyStart(written)) {
      leaving = null;
      if (!sameNav(nav, written)) win.history.replaceState(nav, '');
      written = nav;
      if (state.navReplace) store.setState({ navReplace: false });
      return;
    }
    if (leaving && samePage(nav, leaving)) return;
    leaving = null;
    if (sameNav(nav, written)) return;
    if (samePage(nav, written)) win.history.replaceState(nav, '');
    else win.history.pushState(nav, '');
    written = nav;
  });

  const onPopState = (event: PopStateEvent) => {
    if (!isNav(event.state)) return;
    leaving = navOf(store.getState());
    written = event.state;
    void store.getState().restoreNav(event.state);
  };
  win.addEventListener('popstate', onPopState);

  return () => {
    unsubscribe();
    win.removeEventListener('popstate', onPopState);
  };
}
