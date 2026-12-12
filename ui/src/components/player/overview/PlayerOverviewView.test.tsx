import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { OverviewAbility, PlayerOverview, Setup } from '../../../api/types';
import { enchantTable, itemTable, talentLayouts } from '../../../gameData';
import { type Filters, initialState, useApp } from '../../../store';
import { playerDetailFixture } from '../../../test/reportFixtures';
import { PlayerOverviewView } from './PlayerOverviewView';

vi.mock('../../../api/client', () => ({ api: {} }));
vi.mock('../../../gameData', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../../gameData')>()),
  itemTable: vi.fn(),
  enchantTable: vi.fn(),
  talentLayouts: vi.fn(),
}));

const ability = (spellId: number, amount: number): OverviewAbility => ({
  spellId,
  actorId: 4,
  actorName: 'Faelan',
  kind: 'own',
  amount,
  support: 0,
  overheal: 0,
  hits: 10,
  crits: 2,
  maxHit: amount / 5,
  ticks: 0,
  pets: 0,
});

const setup: Setup = {
  game: 'retail',
  layoutKey: 62,
  snapshot: { kind: 'pullStart' },
  stats: [
    { key: 'intellect', values: [2_651], primary: true },
    { key: 'crit', values: [1_302, 1_302, 1_302], primary: false },
  ],
  gear: [{ slot: 'head', itemId: 212_456, itemLevel: 639, enchantIds: [0, 0, 0], gems: [] }],
  talents: [],
};

const overview = (state: PlayerOverview['setup']): PlayerOverview => ({
  player: playerDetailFixture.player,
  specName: 'Arcane Mage',
  itemLevel: 334,
  maxHp: 959_000,
  setup: state,
  damage: { total: 60_000_000, rows: [ability(44425, 40_000_000), ability(12294, 20_000_000)] },
  healing: { total: 0, rows: [] },
  taken: { total: 355_265, rows: [{ spellId: 1300001, amount: 355_265, environmental: false }] },
  deaths: [],
  interrupts: [],
  dispels: [],
  roster: playerDetailFixture.roster,
  spells: playerDetailFixture.spells,
});

const abilityFilter: Filters = { ...initialState().filters, ability: [{ kind: 'name', name: 'Arcane Barrage' }] };

beforeEach(() => {
  useApp.setState({ ...initialState(), tab: 'damage', details: [{ kind: 'player', player: 4, view: 'overview' }] });
  vi.mocked(itemTable).mockResolvedValue(null);
  vi.mocked(enchantTable).mockResolvedValue(null);
  vi.mocked(talentLayouts).mockResolvedValue(null);
});

describe('PlayerOverviewView', () => {
  it('unsupported game shows the breakdowns and the note', () => {
    render(<PlayerOverviewView overview={overview({ kind: 'unsupported' })} />);
    expect(screen.getByText('Gear, stats and talents are shown for retail and WoW Forever logs.')).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Gear' })).toBeNull();
    const damage = screen.getByRole('region', { name: 'Damage Done' });
    expect(within(damage).getByText('Arcane Barrage')).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Damage Taken' })).toHaveTextContent('Virulent Spit');
  });

  it('merged pet row names the other pets', () => {
    const pets: OverviewAbility = { ...ability(0, 5_000_000), actorId: 9, actorName: 'Wolf', kind: 'pet', pets: 2 };
    const withPets = overview({ kind: 'missing' });
    render(<PlayerOverviewView overview={{ ...withPets, damage: { total: 65_000_000, rows: [...withPets.damage.rows, pets] } }} />);
    expect(within(screen.getByRole('region', { name: 'Damage Done' })).getByText('Wolf & other pets')).toBeInTheDocument();
  });

  it('missing setup names the player', () => {
    render(<PlayerOverviewView overview={overview({ kind: 'missing' })} />);
    expect(screen.getByText('No setup logged for Faelan in this pull.')).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Damage Done' })).toBeInTheDocument();
  });

  it('older snapshot is labelled', () => {
    render(<PlayerOverviewView overview={overview({ kind: 'logged', ...setup, snapshot: { kind: 'before', unixMs: Date.UTC(2026, 11, 11, 19, 39, 12) } })} />);
    const stats = screen.getByRole('region', { name: 'Logged before the pull at 19:39' });
    expect(within(stats).getByText('2,651')).toBeInTheDocument();
    expect(within(stats).getByText('1,302')).toBeInTheDocument();
  });

  it('item without game data shows its id', async () => {
    vi.mocked(itemTable).mockRejectedValue(new Error('offline'));
    render(<PlayerOverviewView overview={overview({ kind: 'logged', ...setup })} />);
    const gear = screen.getByRole('region', { name: 'Gear' });
    expect(await within(gear).findByText('Item 212456')).toBeInTheDocument();
    expect(gear).toHaveTextContent('639');
  });

  it('item name stays blank while the item table loads', () => {
    vi.mocked(itemTable).mockReturnValue(new Promise(() => {}));
    render(<PlayerOverviewView overview={overview({ kind: 'logged', ...setup })} />);
    const gear = screen.getByRole('region', { name: 'Gear' });
    expect(within(gear).queryByText('Item 212456')).toBeNull();
    expect(gear).toHaveTextContent('639');
  });

  it('filter hint appears with an ability filter', () => {
    useApp.setState({ filters: abilityFilter });
    render(<PlayerOverviewView overview={overview({ kind: 'missing' })} />);
    expect(screen.getByText("Target and ability filters don't apply here.")).toBeInTheDocument();
  });

  it('taken link keeps the filters', async () => {
    useApp.setState({ filters: abilityFilter });
    render(<PlayerOverviewView overview={overview({ kind: 'missing' })} />);
    await userEvent.click(screen.getByRole('button', { name: 'Damage Taken →' }));
    const state = useApp.getState();
    expect(state.tab).toBe('taken');
    expect(state.details).toEqual([]);
    expect(state.filters).toEqual(abilityFilter);
  });
});
