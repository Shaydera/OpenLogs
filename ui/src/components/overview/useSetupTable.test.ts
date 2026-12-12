import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../api/client';
import type { SetupRow, SetupTable } from '../../api/types';
import { overviewFixture } from '../../test/overviewFixture';
import { useSetupTable } from './useSetupTable';

vi.mock('../../api/client', () => ({ api: { setupTable: vi.fn() } }));

function row(actorId: number): SetupRow {
  return { actorId, itemLevel: 600 + actorId, className: 'Mage', setup: { kind: 'missing' } };
}

function table(...ids: number[]): SetupTable {
  return { rows: ids.map(row) };
}

describe('useSetupTable', () => {
  beforeEach(() => { vi.mocked(api.setupTable).mockReset(); });

  it('maps the rows by actor', async () => {
    vi.mocked(api.setupTable).mockResolvedValue(table(1, 2));
    const { result } = renderHook(() => useSetupTable('log', 0, overviewFixture));
    expect(result.current.rows).toBeNull();
    await waitFor(() => expect(result.current.rows).not.toBeNull());
    expect([...result.current.rows!.keys()]).toEqual([1, 2]);
    expect(result.current.rows!.get(2)?.itemLevel).toBe(602);
    expect(result.current.failed).toBe(false);
  });

  it('keeps only the answer for the latest whole', async () => {
    let resolveFirst!: (value: SetupTable) => void;
    vi.mocked(api.setupTable)
      .mockReturnValueOnce(new Promise((resolve) => (resolveFirst = resolve)))
      .mockResolvedValueOnce(table(7));
    const { result, rerender } = renderHook(({ whole }) => useSetupTable('log', 0, whole), {
      initialProps: { whole: overviewFixture },
    });
    rerender({ whole: { ...overviewFixture } });
    await waitFor(() => expect([...(result.current.rows?.keys() ?? [])]).toEqual([7]));
    await act(async () => resolveFirst(table(1)));
    expect([...result.current.rows!.keys()]).toEqual([7]);
  });

  it('reports a failed call', async () => {
    vi.mocked(api.setupTable).mockRejectedValue(new Error('boom'));
    const { result } = renderHook(() => useSetupTable('log', 0, overviewFixture));
    await waitFor(() => expect(result.current.failed).toBe(true));
    expect(result.current.rows).toBeNull();
  });

  it('clears the rows while another pull loads but keeps them for a new whole of the same pull', async () => {
    vi.mocked(api.setupTable).mockResolvedValueOnce(table(1));
    const { result, rerender } = renderHook(({ fight, whole }) => useSetupTable('log', fight, whole), {
      initialProps: { fight: 0, whole: overviewFixture },
    });
    await waitFor(() => expect(result.current.rows).not.toBeNull());
    vi.mocked(api.setupTable).mockReturnValue(new Promise(() => {}));
    rerender({ fight: 0, whole: { ...overviewFixture } });
    expect(result.current.rows).not.toBeNull();
    rerender({ fight: 1, whole: overviewFixture });
    expect(result.current).toEqual({ rows: null, failed: false });
  });
});
