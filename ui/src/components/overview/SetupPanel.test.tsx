import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../api/client';
import { setCurrentLog } from '../../currentGame';
import type { SetupRow } from '../../api/types';
import { enchantTable, itemTable, talentLayouts } from '../../gameData';
import { initialState, useApp } from '../../store';
import { overviewFixture } from '../../test/overviewFixture';
import { SetupPanel } from './SetupPanel';

vi.mock('../../api/client', () => ({ api: { setupTable: vi.fn() } }));
vi.mock('../../gameData', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../gameData')>()),
  itemTable: vi.fn(),
  enchantTable: vi.fn(),
  talentLayouts: vi.fn(),
}));

const logged = (actorId: number): SetupRow => ({
  actorId,
  itemLevel: 639,
  className: null,
  setup: {
    kind: 'logged',
    game: 'retail',
    layoutKey: null,
    snapshot: { kind: 'pullStart' },
    stats: [],
    gear: [{ slot: 'head', itemId: 212_456, itemLevel: 639, enchantIds: [0, 0, 0], gems: [] }],
    talents: [],
  },
});

const rowOf = (name: string) => screen.getByRole('rowheader', { name: new RegExp(name) }).closest('tr')!;

beforeEach(() => {
  setCurrentLog(null);
  useApp.setState(initialState());
  vi.mocked(itemTable).mockResolvedValue(null);
  vi.mocked(enchantTable).mockResolvedValue(null);
  vi.mocked(talentLayouts).mockResolvedValue(null);
});

describe('SetupPanel', () => {
  it('opens the player overview from a name', async () => {
    const openPlayer = vi.fn().mockResolvedValue(undefined);
    useApp.setState({ openPlayer });
    vi.mocked(api.setupTable).mockResolvedValue({ rows: [1, 2, 3, 4].map(logged) });
    render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    await userEvent.click(await screen.findByRole('button', { name: 'Faelan' }));
    expect(openPlayer).toHaveBeenCalledWith(4, 'overview');
  });

  it('keeps a roster player without a logged setup', async () => {
    vi.mocked(api.setupTable).mockResolvedValue({ rows: [logged(1), logged(2), { actorId: 3, itemLevel: null, className: null, setup: { kind: 'missing' } }] });
    render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    await screen.findByRole('button', { name: 'Edrin' });
    expect(within(rowOf('Wendel')).getByText('No setup logged')).toBeInTheDocument();
    expect(within(rowOf('Faelan')).getByText('No setup logged')).toBeInTheDocument();
    expect(within(rowOf('Edrin')).queryByText('No setup logged')).toBeNull();
  });

  it('shows no panel for a game without setups', async () => {
    vi.mocked(api.setupTable).mockResolvedValue({ rows: [1, 2, 3, 4].map((actorId) => ({ actorId, itemLevel: null, className: null, setup: { kind: 'unsupported' } })) });
    render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    await act(async () => {});
    expect(api.setupTable).toHaveBeenCalled();
    expect(screen.queryByRole('heading', { name: 'Setup' })).toBeNull();
  });

  it('lists the choice node in the legend only for retail', async () => {
    vi.mocked(talentLayouts).mockResolvedValue({});
    vi.mocked(api.setupTable).mockResolvedValue({ rows: [1, 2, 3, 4].map(logged) });
    const { unmount } = render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    expect(await screen.findByText('Choice node')).toBeInTheDocument();
    unmount();
    setCurrentLog({ dataGame: 'forever' });
    render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    await screen.findByText('Points in a multi-rank talent');
    expect(screen.queryByText('Choice node')).toBeNull();
  });

  it('shows the logged talent points when no talent tree can be drawn', async () => {
    const withTalents = (actorId: number): SetupRow => {
      const row = logged(actorId);
      return row.setup.kind === 'logged' ? { ...row, setup: { ...row.setup, layoutKey: 577, talents: [{ node: 1, entry: 2, rank: 1 }, { node: 3, entry: 4, rank: 2 }] } } : row;
    };
    vi.mocked(api.setupTable).mockResolvedValue({ rows: [1, 2, 3, 4].map(withTalents) });
    render(<SetupPanel logId="log" fightIndex={0} whole={overviewFixture} />);
    expect(await screen.findByText('Talent trees are missing from the game data')).toBeInTheDocument();
    expect(within(rowOf('Edrin')).getByText('3 points as logged')).toBeInTheDocument();
    expect(screen.queryByText('Choice node')).toBeNull();
  });
});
