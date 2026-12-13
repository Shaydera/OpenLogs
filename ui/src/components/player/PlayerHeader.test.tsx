import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { playerDetailFixture } from '../../test/reportFixtures';
import { PlayerHeader } from './PlayerHeader';

vi.mock('../../api/client', () => ({ api: {} }));

describe('PlayerHeader', () => {
  it("shows the player's name and facts", () => {
    render(<PlayerHeader detail={playerDetailFixture} />);
    expect(screen.getByRole('heading', { level: 1, name: 'Faelan' })).toBeInTheDocument();
    const facts = screen.getByText('Arcane Mage').parentElement!;
    expect(facts).toHaveTextContent('DPS');
    expect(facts).toHaveTextContent('Item level 334');
    expect(facts).toHaveTextContent('Max HP 959k');
  });
});
