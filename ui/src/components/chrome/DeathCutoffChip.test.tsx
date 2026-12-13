import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState, useApp } from '../../store';
import { DeathCutoffChip } from './DeathCutoffChip';

vi.mock('../../api/client', () => ({ api: {} }));

const raidLog = { fights: [{ index: 1, run: null }] } as never;
const overview = (cutoffMs: number | null, deaths = 0) =>
  ({ timeline: { durationMs: 300_000, cutoffMs, markers: { deaths: Array.from({ length: deaths }, (_, i) => ({ t: i * 1000, player: i })) } } }) as never;

const field = () => screen.getByRole<HTMLInputElement>('spinbutton', { name: 'Stop at player death' });

function sentence(): string {
  const read = (node: Node): string =>
    node instanceof HTMLInputElement ? node.value : node instanceof Element ? Array.from(node.childNodes).map(read).join('') : (node.textContent ?? '');
  return read(field().parentElement!.parentElement!);
}

beforeEach(() => {
  const setDeathCutoff = vi.fn(async (deathCutoff) => useApp.setState({ deathCutoff }));
  useApp.setState({ ...initialState(), log: raidLog, view: { kind: 'fight', fightIndex: 1 }, setDeathCutoff });
});

describe('DeathCutoffChip', () => {
  it('names the death and its time and clears the cutoff', async () => {
    useApp.setState({ deathCutoff: 3, overviewCutoff: 3, overview: overview(130_320) });
    render(<DeathCutoffChip />);
    expect(sentence()).toBe('Until the 3rd death');
    expect(screen.getByText('2:10.3')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Show the whole pull' }));
    expect(useApp.getState().setDeathCutoff).toHaveBeenCalledWith(null);
  });

  it('says when the pull never reached that death', () => {
    useApp.setState({ deathCutoff: 5, overviewCutoff: 5, overview: overview(null, 4) });
    render(<DeathCutoffChip />);
    expect(sentence()).toBe('Until the 5th death · not reached');
  });

  it('says nothing was cut when the death ends the pull', () => {
    useApp.setState({ deathCutoff: 5, overviewCutoff: 5, overview: overview(null, 5) });
    render(<DeathCutoffChip />);
    expect(sentence()).toBe('Until the 5th death · nothing cut');
  });

  it('shows no time of an older cutoff while the new one loads', () => {
    useApp.setState({ deathCutoff: 5, overviewCutoff: 3, overview: overview(130_320) });
    render(<DeathCutoffChip />);
    expect(sentence()).toBe('Until the 5th death');
    expect(screen.queryByText('2:10.3')).toBeNull();
  });

  it('counts only the cut pulls on a set', () => {
    const setPulls = Array.from({ length: 10 }, (_, i) => ({ fightIndex: i + 1, cutoffMs: i === 0 ? null : 60_000 })) as never;
    useApp.setState({ deathCutoff: 3, overviewCutoff: 3, view: { kind: 'set' } as never, overview: overview(null), setPulls });
    render(<DeathCutoffChip />);
    expect(sentence()).toBe('Each pull until its 3rd death');
    expect(screen.getByText('9 of 10 pulls cut')).toBeInTheDocument();
  });

  it('renders nothing without a cutoff or on a whole run', () => {
    const { container, rerender } = render(<DeathCutoffChip />);
    expect(container).toBeEmptyDOMElement();
    useApp.setState({ deathCutoff: 2, overview: overview(1000), log: { fights: [{ index: 1, run: { key: 'r' } }] } as never });
    rerender(<DeathCutoffChip />);
    expect(container).toBeEmptyDOMElement();
  });

  describe('editing the death number', () => {
    beforeEach(() => useApp.setState({ deathCutoff: 3, overviewCutoff: 3, overview: overview(130_320) }));

    it('applies a typed number while typing, with the ordinal following it', async () => {
      render(<DeathCutoffChip />);
      await userEvent.clear(field());
      await userEvent.type(field(), '12');
      expect(sentence()).toBe('Until the 12th death');
      await waitFor(() => expect(useApp.getState().setDeathCutoff).toHaveBeenCalledWith(12));
      expect(useApp.getState().setDeathCutoff).toHaveBeenCalledTimes(1);
      expect(field()).toHaveFocus();
    });

    describe('with a typed number still waiting', () => {
      beforeEach(() => {
        vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
        return () => vi.useRealTimers();
      });
      const typeSeven = () => fireEvent.change(field(), { target: { value: '7' } });

      it('keeps the cutoff on Escape', () => {
        render(<DeathCutoffChip />);
        typeSeven();
        fireEvent.keyDown(field(), { key: 'Escape' });
        expect(field()).toHaveValue(3);
        vi.advanceTimersByTime(60_000);
        expect(useApp.getState().setDeathCutoff).not.toHaveBeenCalled();
      });

      it('drops it once another pull is shown', () => {
        render(<DeathCutoffChip />);
        typeSeven();
        act(() => useApp.setState({ view: { kind: 'fight', fightIndex: 2 } }));
        vi.advanceTimersByTime(60_000);
        expect(useApp.getState().setDeathCutoff).not.toHaveBeenCalled();
      });

      it('applies it when the field goes away without a blur', () => {
        const { unmount } = render(<DeathCutoffChip />);
        typeSeven();
        unmount();
        expect(useApp.getState().setDeathCutoff).toHaveBeenCalledWith(7);
      });
    });

    it('steps to the next or previous death from the arrows, never below the first', async () => {
      render(<DeathCutoffChip />);
      await userEvent.click(screen.getByRole('button', { name: 'One death later' }));
      expect(useApp.getState().setDeathCutoff).toHaveBeenLastCalledWith(4);
      expect(sentence()).toBe('Until the 4th death');

      act(() => useApp.setState({ deathCutoff: 1, overviewCutoff: 1 }));
      expect(screen.getByRole('button', { name: 'One death earlier' })).toBeDisabled();
    });

    it('steps into range from a typed number beyond it', async () => {
      render(<DeathCutoffChip />);
      fireEvent.change(field(), { target: { value: '1000' } });
      await userEvent.click(screen.getByRole('button', { name: 'One death later' }));
      expect(useApp.getState().setDeathCutoff).toHaveBeenLastCalledWith(999);
    });

    it('steps from a typed number that is still waiting', async () => {
      render(<DeathCutoffChip />);
      fireEvent.change(field(), { target: { value: '7' } });
      await userEvent.click(screen.getByRole('button', { name: 'One death earlier' }));
      expect(useApp.getState().setDeathCutoff).toHaveBeenLastCalledWith(6);
      expect(field()).toHaveValue(6);
    });

    it('turns the cutoff off when the emptied field is left', async () => {
      render(<DeathCutoffChip />);
      await userEvent.clear(field());
      await userEvent.tab();
      expect(useApp.getState().setDeathCutoff).toHaveBeenLastCalledWith(null);
    });
  });
});
