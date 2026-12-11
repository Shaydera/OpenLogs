import { useEffect, useState } from 'react';
import type { DataGame } from '../../../api/types';

/** A setup table of `game`; `undefined` while it loads, `null` when the export lacks it and when the fetch failed. */
export function useGameTable<T>(load: (game: DataGame) => Promise<T | null>, game: DataGame): T | null | undefined {
  const [loaded, setLoaded] = useState<{ game: DataGame; table: T | null } | null>(null);
  useEffect(() => {
    let current = true;
    void load(game)
      .catch(() => null)
      .then((table) => current && setLoaded({ game, table }));
    return () => {
      current = false;
    };
  }, [load, game]);
  return loaded?.game === game ? loaded.table : undefined;
}
