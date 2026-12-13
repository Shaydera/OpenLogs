import { cleanup, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState, useApp } from '../../store';
import { overviewFixture } from '../../test/overviewFixture';
import { ViewLens } from './ViewLens';

vi.mock('../../api/client', () => ({ api: {} }));

beforeEach(() => {
  useApp.setState({ ...initialState(), filterOptions: vi.fn(async () => []) });
});

describe('ViewLens', () => {
  it('shows the Overview as friendlies only and offers the own side on a filter tab', () => {
    useApp.setState({ tab: 'overview', filters: { ...initialState().filters, perspective: 'enemy' } });
    const { rerender } = render(<ViewLens />);
    expect(screen.getByRole('button', { name: 'Friendlies' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Enemies' })).toBeDisabled();
    expect(screen.queryByRole('button', { name: /All enemies/ })).toBeNull();
    useApp.setState({ tab: 'taken' });
    rerender(<ViewLens />);
    expect(screen.getByRole('button', { name: 'Enemies' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: /Taken by.*All enemies/ })).toBeEnabled();
  });

  it('the lens shows "Player: All players" on every tab of a pull viewed as friendlies', () => {
    for (const tab of ['overview', 'damage', 'deaths'] as const) {
      useApp.setState({ view: { kind: 'fight', fightIndex: 0 }, overview: overviewFixture, tab });
      render(<ViewLens />);
      expect(screen.getByRole('button', { name: /All players/ })).toBeInTheDocument();
      cleanup();
    }
  });

  it('a pet on the own side keeps the plain filter, showing the pet', () => {
    useApp.setState({
      view: { kind: 'fight', fightIndex: 0 },
      overview: overviewFixture,
      tab: 'damage',
      filters: { ...initialState().filters, own: [{ kind: 'pet', owner: 4, name: 'Water Elemental' }] },
    });
    render(<ViewLens />);
    expect(screen.getByRole('button', { name: /Source.*Water Elemental/ })).toBeInTheDocument();
  });

  it('viewed as enemies the lens keeps the plain filter', () => {
    useApp.setState({
      view: { kind: 'fight', fightIndex: 0 },
      overview: overviewFixture,
      tab: 'damage',
      filters: { ...initialState().filters, perspective: 'enemy' },
    });
    render(<ViewLens />);
    expect(screen.getByRole('button', { name: /Source.*All enemies/ })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /All players/ })).toBeNull();
  });
});
