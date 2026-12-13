import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { FightRow, LogView } from '../../api/types';
import { initialState, useApp } from '../../store';
import { compareLogFixture } from '../../test/compareFixture';
import { overviewFixture } from '../../test/overviewFixture';
import { FightTopBar } from './FightTopBar';

vi.mock('../../api/client', () => ({ api: {} }));

const [ulatekWipe, , ulatekKill] = compareLogFixture.fights;
const second: FightRow = { ...ulatekWipe, index: 4, startUnixMs: Date.UTC(2026, 9, 7, 19, 41) };
const vexie: FightRow = { ...ulatekWipe, index: 5, encounterId: 3009, name: 'Vexie and the Geargrinders', startUnixMs: Date.UTC(2026, 9, 7, 20, 5) };
const trash: FightRow = { ...ulatekWipe, index: 6, encounterId: 0, name: 'Venomfang Juggernaut', outcome: 'kill', bossHpPercent: null, combat: { enemyCount: 3 } };
const LOG: LogView = { ...compareLogFixture, fights: [...compareLogFixture.fights, second, vexie, trash] };
const switchTo = vi.fn(async () => {});

function showPull(row: FightRow) {
  useApp.setState({ view: { kind: 'fight', fightIndex: row.index } });
  return render(<FightTopBar row={row} />);
}

const menuButton = () => screen.getByRole('button', { name: /choose another pull/ });
const menu = () => screen.getByRole('group', { name: 'Pulls in this log' });

beforeEach(() => {
  vi.clearAllMocks();
  useApp.setState({ ...initialState(), log: LOG, overview: overviewFixture, switchTo });
});

describe('pull menu', () => {
  it('lists every boss with its pulls and their start times and marks the shown one', async () => {
    showPull(ulatekWipe);
    await userEvent.click(menuButton());
    expect(within(menu()).getByRole('region', { name: "Ula'tek" })).toBeInTheDocument();
    expect(within(menu()).getByRole('region', { name: 'Vexie and the Geargrinders' })).toBeInTheDocument();
    const shown = within(menu()).getByRole('button', { name: "Open pull 1 of Ula'tek" });
    expect(shown).toHaveAttribute('aria-current', 'true');
    expect(shown).toHaveTextContent('19:10');
    expect(shown).toHaveFocus();
  });

  it('choosing a pull switches to it and closes the menu', async () => {
    showPull(ulatekWipe);
    await userEvent.click(menuButton());
    await userEvent.click(within(menu()).getByRole('button', { name: 'Open pull 1 of Vexie and the Geargrinders' }));
    expect(switchTo).toHaveBeenCalledWith({ kind: 'fight', fightIndex: vexie.index });
    expect(screen.queryByRole('group', { name: 'Pulls in this log' })).not.toBeInTheDocument();
    expect(menuButton()).toHaveFocus();
  });

  it('the arrows step within the boss and stop at the ends', async () => {
    showPull(ulatekWipe);
    expect(screen.getByRole('button', { name: 'Previous pull' })).toBeDisabled();
    await userEvent.click(screen.getByRole('button', { name: 'Next pull' }));
    expect(switchTo).toHaveBeenCalledWith({ kind: 'fight', fightIndex: ulatekKill.index });
  });

  it('arrow keys and Enter choose a pull, Escape closes back to the button', async () => {
    showPull(ulatekWipe);
    await userEvent.click(menuButton());
    await userEvent.keyboard('{ArrowDown}');
    expect(within(menu()).getByRole('button', { name: "Open pull 3 of Ula'tek" })).toHaveFocus();
    await userEvent.keyboard('{Enter}');
    expect(switchTo).toHaveBeenCalledWith({ kind: 'fight', fightIndex: ulatekKill.index });

    await userEvent.click(menuButton());
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('group', { name: 'Pulls in this log' })).not.toBeInTheDocument();
    expect(menuButton()).toHaveFocus();
  });

  it('a set opens from the menu and combat pulls wait in a fold', async () => {
    showPull(ulatekWipe);
    await userEvent.click(menuButton());
    await userEvent.click(within(menu()).getByRole('button', { name: /Open All wipes of Ula'tek/ }));
    expect(switchTo).toHaveBeenCalledWith({ kind: 'set', set: { kind: 'wipes', encounterId: 3492, difficulty: 15, fights: [1, 4] } });

    await userEvent.click(menuButton());
    expect(within(menu()).queryByRole('button', { name: /Venomfang Juggernaut/ })).not.toBeInTheDocument();
    await userEvent.click(within(menu()).getByRole('button', { name: /Combat pulls/ }));
    expect(within(menu()).getByRole('button', { name: /Venomfang Juggernaut/ })).toBeInTheDocument();
  });

  it('stepping by keyboard keeps focus on the arrow', async () => {
    showPull(ulatekWipe);
    screen.getByRole('button', { name: 'Next pull' }).focus();
    await userEvent.keyboard('{Enter}');
    expect(switchTo).toHaveBeenCalledWith({ kind: 'fight', fightIndex: ulatekKill.index });
    expect(screen.getByRole('button', { name: 'Next pull' })).toHaveFocus();
  });
});
