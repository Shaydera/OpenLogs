import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState, useApp } from '../../store';
import { overviewFixture } from '../../test/overviewFixture';
import { PlayerFocusChip } from './PlayerFocusChip';

vi.mock('../../api/client', () => ({ api: {} }));

const focusOn = (actorId: number) => ({ ...initialState().filters, own: [{ kind: 'player' as const, actorId }] });

beforeEach(() => {
  useApp.setState({
    ...initialState(),
    view: { kind: 'fight', fightIndex: 0 },
    overview: overviewFixture,
    filters: focusOn(4),
    focusPlayer: vi.fn(async () => {}),
  });
});

describe('PlayerFocusChip', () => {
  it('the chip names the focused player and clears with ×, closing an open menu', async () => {
    render(<PlayerFocusChip />);
    expect(screen.getByText('Faelan')).toBeInTheDocument();
    expect(screen.getByText('Arcane Mage')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Switch player' }));
    await userEvent.click(screen.getByRole('button', { name: 'Show all players' }));
    expect(useApp.getState().focusPlayer).toHaveBeenCalledWith(null);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('keeps naming the focused player while a switched pull loads', () => {
    render(<PlayerFocusChip />);
    act(() => useApp.setState({ overview: null }));
    expect(screen.getByText('Faelan')).toBeInTheDocument();
  });

  it("the chip's menu focuses another player", async () => {
    render(<PlayerFocusChip />);
    await userEvent.click(screen.getByRole('button', { name: 'Switch player' }));
    const menu = screen.getByRole('dialog', { name: 'Player' });
    expect(within(menu).getByRole('button', { name: /Faelan/ })).toHaveAttribute('aria-current', 'true');
    await userEvent.click(within(within(menu).getByRole('region', { name: 'Healers' })).getByRole('button', { name: /Pyrrin/ }));
    expect(useApp.getState().focusPlayer).toHaveBeenLastCalledWith(2);
    expect(screen.queryByRole('dialog')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Switch player' }));
    await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'All players' }));
    expect(useApp.getState().focusPlayer).toHaveBeenLastCalledWith(null);
  });

  it('opens from the keyboard and focuses the first player found with Enter', async () => {
    useApp.setState({ filters: initialState().filters });
    render(<PlayerFocusChip />);
    await userEvent.tab();
    await userEvent.keyboard('{Enter}');
    await userEvent.type(screen.getByRole('searchbox', { name: 'Find a player' }), 'wen{Enter}');
    expect(useApp.getState().focusPlayer).toHaveBeenCalledWith(3);
  });
});
