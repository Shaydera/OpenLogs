import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { api } from './api/client';
import type { ChosenLog } from './api/logSource';
import type { FightRow, LogView, QuickOverview, SetCommand, SetOverview } from './api/types';
import { startNavHistory } from './navHistory';
import { focusedPlayer, initialState, useApp } from './store';
import { comparisonFixture } from './test/compareFixture';
import { overviewFixture } from './test/overviewFixture';
import { abilityDetailFixture, damageReportFixture, breakdownFixture, castsReportFixture, playerDetailFixture } from './test/reportFixtures';

vi.mock('./api/client', () => ({
  api: {
    openLog: vi.fn(),
    recentLogs: vi.fn(),
    quickOverview: vi.fn(),
    damageDoneReport: vi.fn(),
    breakdownReport: vi.fn(),
    playerDetail: vi.fn(),
    abilityDetail: vi.fn(),
    castsReport: vi.fn(),
    pullSet: vi.fn(),
    comparePulls: vi.fn(),
    timeline: vi.fn(),
    events: vi.fn(),
    canFollow: vi.fn(),
    followLog: vi.fn(),
  },
}));

const LOG = { id: 'log-a', fileName: 'WoWCombatLog-a.txt', fights: [] } as unknown as LogView;
const chosen = (log: LogView): ChosenLog => ({
  name: log.fileName,
  open: async () => ({ id: log.id, name: log.fileName, size: 1, lastModified: 0, read: vi.fn() }),
});

let stop: () => void = () => {};

beforeEach(async () => {
  Object.values(api).forEach((fn) => (fn as Mock).mockReset());
  vi.mocked(api.recentLogs).mockResolvedValue([]);
  vi.mocked(api.openLog).mockResolvedValue(LOG);
  vi.mocked(api.canFollow).mockReturnValue(false);
  vi.mocked(api.quickOverview).mockResolvedValue(overviewFixture);
  vi.mocked(api.damageDoneReport).mockResolvedValue(damageReportFixture);
  vi.mocked(api.breakdownReport).mockResolvedValue(breakdownFixture);
  vi.mocked(api.playerDetail).mockResolvedValue(playerDetailFixture);
  vi.mocked(api.abilityDetail).mockResolvedValue(abilityDetailFixture);
  vi.mocked(api.castsReport).mockResolvedValue(castsReportFixture);
  vi.mocked(api.comparePulls).mockResolvedValue(comparisonFixture);
  useApp.setState(initialState());
  stop = startNavHistory();
  await useApp.getState().openLog(chosen(LOG));
});

afterEach(() => stop());

/** Moves through the history and waits until the restored page has loaded. */
async function travel(move: () => void) {
  const popped = new Promise((resolve) => window.addEventListener('popstate', resolve, { once: true }));
  move();
  await popped;
  await vi.waitFor(() => expect(useApp.getState().fightLoading || useApp.getState().reportLoading).toBe(false));
}

/** Moves through the history without waiting for the restore. */
async function pop(move: () => void) {
  const popped = new Promise((resolve) => window.addEventListener('popstate', resolve, { once: true }));
  move();
  await popped;
}

function deferred() {
  let resolve: (value: unknown) => void = () => {};
  const promise = new Promise((res) => (resolve = res));
  return { promise, resolve };
}

describe('back and forward', () => {
  it('adds a step for each page change and none for filter, range or option changes', async () => {
    const start = history.length;
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().focusPlayer(2);
    await useApp.getState().select('target', { kind: 'player', actorId: 3 });
    await useApp.getState().setRange({ startMs: 0, endMs: 60_000 });
    await useApp.getState().setIncludeOverkill(true);
    expect(history.length - start).toBe(3);
  });

  it('back restores the tab and focus within a pull, forward returns', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().focusPlayer(2);

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, tab: 'damage', details: [] });
    expect(focusedPlayer(useApp.getState())).toBeNull();
    await travel(() => history.forward());
    expect(focusedPlayer(useApp.getState())).toBe(2);
    expect(api.playerDetail).toHaveBeenLastCalledWith(LOG.id, 1, 2, 'damage', expect.anything(), expect.anything());
  });

  it('back across a pull switch reopens the earlier pull on its page', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 2 });

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, tab: 'damage' });
    expect(api.damageDoneReport).toHaveBeenLastCalledWith(LOG.id, 1, expect.anything());
  });

  it('a restore adds no step', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    const length = history.length;
    await travel(() => history.back());
    expect(history.length).toBe(length);
    await travel(() => history.forward());
    expect(useApp.getState().tab).toBe('damage');
  });

  it('a snapshot of another log shows the pull list of the open log', async () => {
    await useApp.getState().openFight(1);
    const shown = history.state as object;
    window.dispatchEvent(new PopStateEvent('popstate', { state: { ...shown, logId: 'other-log' } }));
    await vi.waitFor(() => expect(useApp.getState().view).toEqual({ kind: 'start' }));
    expect(useApp.getState().log).toBe(LOG);
  });

  it('a step saved before the focus joined the history is not restored', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    const { focus: _, ...older } = history.state as Record<string, unknown>;
    window.dispatchEvent(new PopStateEvent('popstate', { state: { ...older, tab: 'casts' } }));
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(useApp.getState()).toMatchObject({ tab: 'damage', filters: { own: [] } });
  });

  it('back from a comparison returns to the pull', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().openComparison(2);

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, comparison: null });
    await travel(() => history.forward());
    expect(useApp.getState().comparison).toMatchObject({ a: 1, b: 2 });
  });

  it('an ability page is one step and back returns to the player page', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().focusPlayer(4);
    const start = history.length;
    await useApp.getState().openAbility(abilityDetailFixture.spellId, null);
    expect(history.length - start).toBe(1);

    await travel(() => history.back());
    expect(useApp.getState().details).toEqual([]);
    expect(focusedPlayer(useApp.getState())).toBe(4);
  });

  it('back from an ability page opened on Casts returns to Casts without a focus', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('casts');
    await useApp.getState().openAbilityOf(4, abilityDetailFixture.spellId, 'damage');
    expect(focusedPlayer(useApp.getState())).toBe(4);

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ tab: 'casts', details: [] });
    expect(focusedPlayer(useApp.getState())).toBeNull();
    expect(vi.mocked(api.castsReport).mock.calls.at(-1)![3]).toMatchObject({ source: [] });
    await travel(() => history.forward());
    expect(useApp.getState()).toMatchObject({ tab: 'damage', details: [expect.objectContaining({ kind: 'ability', player: 4 })] });
    expect(focusedPlayer(useApp.getState())).toBe(4);
  });

  it('entering all pulls drops the focus and back brings it back', async () => {
    const setOverview: SetOverview = { overview: overviewFixture, pulls: [] };
    vi.mocked(api.pullSet).mockImplementation(async (_log, _fights, commands: SetCommand[]) =>
      commands.map(({ command }) => (command === 'quick_overview' ? setOverview : command === 'damage_done_report' ? damageReportFixture : breakdownFixture)),
    );
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().focusPlayer(2);
    await useApp.getState().switchTo({ kind: 'set', set: { kind: 'all', encounterId: 3492, difficulty: 15, fights: [1, 2] } });
    expect(useApp.getState()).toMatchObject({ view: { kind: 'set' }, tab: 'damage', filters: { own: [] } });

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, tab: 'damage' });
    expect(focusedPlayer(useApp.getState())).toBe(2);
    expect(api.playerDetail).toHaveBeenLastCalledWith(LOG.id, 1, 2, 'damage', expect.anything(), expect.anything());
  });

  it('following a live log with a focus moves the focus in one step, and back returns to the earlier pull', async () => {
    const wipe = (index: number) => ({ index, encounterId: 3492, name: "Ula'tek", difficulty: 15, difficultyLabel: 'Heroic', outcome: 'wipe', durationMs: 120_000, bossHpPercent: 40, playerCount: 20, startUnixMs: index * 600_000, zone: 'The Venomous Abyss', run: null, runIndex: null, combat: null }) as FightRow;
    const live = { ...LOG, fights: [wipe(1), wipe(2)] } as LogView;
    const shifted: QuickOverview = { ...overviewFixture, players: overviewFixture.players.map((player) => ({ ...player, actorId: player.actorId + 10 })) };
    vi.useFakeTimers();
    try {
      vi.mocked(api.canFollow).mockReturnValue(true);
      vi.mocked(api.followLog).mockResolvedValue(null);
      vi.mocked(api.openLog).mockResolvedValue(live);
      await useApp.getState().openLog(chosen(live));
      await useApp.getState().openFight(2);
      await useApp.getState().setTab('damage');
      await useApp.getState().focusPlayer(2);
      vi.mocked(api.quickOverview).mockResolvedValue(shifted);
      vi.mocked(api.followLog).mockResolvedValueOnce({ ...live, fights: [wipe(1), wipe(2), wipe(3)] });
      await vi.advanceTimersByTimeAsync(2000);
      useApp.getState().setLiveRefresh(false);
    } finally {
      vi.useRealTimers();
    }
    expect(useApp.getState().view).toEqual({ kind: 'fight', fightIndex: 3 });
    expect(focusedPlayer(useApp.getState())).toBe(12);

    vi.mocked(api.quickOverview).mockResolvedValue(overviewFixture);
    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 2 }, tab: 'damage' });
  });

  it('back across a pull switch keeps the report view and death cutoff the switch kept', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().setReportView('timeline');
    await useApp.getState().setDeathCutoff(3);
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 2 });

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, reportView: 'timeline', deathCutoff: 3 });
  });

  it('a switch overtaken by the next one leaves no step behind', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    const second = new Promise<never>(() => {});
    vi.mocked(api.quickOverview).mockReturnValueOnce(second);
    const start = history.length;
    void useApp.getState().switchTo({ kind: 'fight', fightIndex: 2 });
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 3 });
    expect(history.length - start).toBe(1);

    await travel(() => history.back());
    expect(useApp.getState().view).toEqual({ kind: 'fight', fightIndex: 1 });
  });

  it('back over a pull switch brings back the death cutoff the earlier pull had', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().setDeathCutoff(3);
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 2 });
    await useApp.getState().setDeathCutoff(5);

    await travel(() => history.back());
    expect(useApp.getState()).toMatchObject({ view: { kind: 'fight', fightIndex: 1 }, deathCutoff: 3 });
  });

  it('a switch while a restored pull loads cuts the forward steps', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 2 });
    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 3 });
    vi.mocked(api.quickOverview).mockReturnValueOnce(new Promise<never>(() => {}));
    await pop(() => history.back());

    await useApp.getState().switchTo({ kind: 'fight', fightIndex: 4 });
    await travel(() => history.back());
    expect(useApp.getState().view).toEqual({ kind: 'fight', fightIndex: 2 });
  });

  it('a second back while the first restore still loads ends on the second page', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().openComparison(2);
    await useApp.getState().setAttribution('augmented');
    const report = deferred();
    vi.mocked(api.damageDoneReport).mockReturnValueOnce(report.promise as ReturnType<typeof api.damageDoneReport>);

    await pop(() => history.back());
    await pop(() => history.back());
    report.resolve(damageReportFixture);
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(useApp.getState()).toMatchObject({ tab: 'overview', comparison: null });
    expect(history.state).toMatchObject({ tab: 'overview' });
  });

  it('closing a comparison reached by forward shows the report again', async () => {
    await useApp.getState().openFight(1);
    await useApp.getState().setTab('damage');
    await useApp.getState().openComparison(2);
    await travel(() => history.back());
    await travel(() => history.forward());

    await useApp.getState().closeComparison();
    expect(useApp.getState()).toMatchObject({ comparison: null, report: { tab: 'damage' } });
  });
});

describe('history writes', () => {
  it('a store change before a restore shows the popped page adds no step', () => {
    stop();
    const listeners: ((event: PopStateEvent) => void)[] = [];
    const win = {
      history: { pushState: vi.fn(), replaceState: vi.fn() },
      addEventListener: (_type: string, listener: (event: PopStateEvent) => void) => listeners.push(listener),
      removeEventListener: () => {},
    } as unknown as Window;
    useApp.setState({ restoreNav: vi.fn(async () => {}) });
    stop = startNavHistory(useApp, win);
    const shown = { logId: LOG.id, view: { kind: 'start' }, tab: 'damage', details: [], detailOrigin: null, comparison: null, focus: null };

    listeners.forEach((listener) => listener(new PopStateEvent('popstate', { state: shown })));
    useApp.setState({ viewLoading: false });
    expect(win.history.pushState).not.toHaveBeenCalled();
  });
});

