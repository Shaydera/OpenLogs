import { useEffect, useState } from 'react';
import { api } from '../../api/client';
import type { QuickOverview, SetupRow } from '../../api/types';

type Answer = { rows: Map<number, SetupRow> | null; failed: boolean };
type Stored = Answer & { logId: string; fightIndex: number };

/** Clears while another pull loads; a new `whole` of the same pull keeps the shown rows until its answer arrives. */
export function useSetupTable(logId: string, fightIndex: number, whole: QuickOverview): Answer {
  const [stored, setStored] = useState<Stored | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.setupTable(logId, fightIndex).then(
      (table) => !cancelled && setStored({ logId, fightIndex, rows: new Map(table.rows.map((row) => [row.actorId, row])), failed: false }),
      () => !cancelled && setStored({ logId, fightIndex, rows: null, failed: true }),
    );
    return () => {
      cancelled = true;
    };
  }, [logId, fightIndex, whole]);

  return stored?.logId === logId && stored.fightIndex === fightIndex ? stored : { rows: null, failed: false };
}
