import { useState, useSyncExternalStore } from 'react';
import type { RaidRoom, ReplayData } from '../../api/types';
import { iconTables, roomOf, subscribeIconTables } from '../../gameData';
import { type ReplayView, useApp } from '../../store';

const raidRoomTable = () => iconTables().raidRooms;

export interface ReplayRoom {
  /** Whether the pull has a choice of views; only bosses have rooms. */
  offered: boolean;
  /** The room to show; `null` for the flat map. */
  room: RaidRoom | null;
  /** Why the 3D view picked for this pull is not shown: the boss has no room, or it could not be opened. */
  problem: 'missing' | 'failed' | null;
  fail(): void;
  /** Picks a view; 3D again after it failed is another try. */
  pick(view: ReplayView): void;
}

export function useReplayRoom(data: ReplayData): ReplayRoom {
  const room = roomOf(useSyncExternalStore(subscribeIconTables, raidRoomTable), data);
  const wants3d = useApp((s) => s.replay.view) === '3d';
  const setReplayView = useApp((s) => s.setReplayView);
  const [pickedFor, setPickedFor] = useState<ReplayData | null>(null);
  const [failedFor, setFailedFor] = useState<ReplayData | null>(null);
  const failed = wants3d && room !== null && failedFor === data;
  const missing = wants3d && room === null && pickedFor === data;
  return {
    offered: data.encounterId > 0,
    room: wants3d && !failed ? room : null,
    problem: failed ? 'failed' : missing ? 'missing' : null,
    fail: () => setFailedFor(data),
    pick(view) {
      setPickedFor(data);
      setFailedFor(null);
      setReplayView(view);
    },
  };
}
