import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Outcome, RaidRoomTable, ReplayData } from '../../api/types';
import { initialState, useApp } from '../../store';
import { replayFixture } from '../../test/replayFixture';
import { fitCamera, toScreen } from './camera';
import { ReplayTab } from './ReplayTab';
import type { OpenRoom, RoomOptions } from './room/openRoom';
import { flatCamera } from './stageCamera';
import { STAGE_PAD_PX, indexStage } from './stageDraw';

vi.mock('../../api/client', () => ({ api: {} }));

const RAID = 3004;
const rooms: RaidRoomTable = { builds: {}, rooms: { [replayFixture.encounterId]: { file: 'a.room', raid: RAID, centre: [100, 200], floor: 0, radius: 80 } }, masks: [], models: {} };
vi.mock('../../gameData', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../gameData')>()),
  iconTables: () => tables,
  loadIconTables: () => {},
  subscribeIconTables: () => () => {},
}));
const tables = { spells: null, portraits: null, mapArt: null, raidMaps: null, raidRooms: rooms };

const openRoom = vi.hoisted(() => vi.fn<(options: RoomOptions) => Promise<OpenRoom>>());
vi.mock('./room/openRoom', () => ({ openRoom }));

const W = 640;
const H = 480;
const inRoom: ReplayData = { ...replayFixture, instanceId: RAID };
const aRoom = () => ({ canvas: document.createElement('canvas'), camera: flatCamera(null), index: indexStage(replayFixture, null), render: vi.fn<OpenRoom['render']>(), loading: false, bodyOf: () => null, longestFallMs: 0, drawPlates: () => ({ hit: () => null }), dispose: vi.fn() });
const button = (name: string) => screen.getByRole('button', { name });
const show = (data: ReplayData) => act(() => useApp.setState({ replayData: data }));

beforeEach(() => {
  useApp.setState({ ...initialState(), tab: 'replay', replayData: inRoom });
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, W, H));
});
afterEach(() => {
  vi.restoreAllMocks();
  openRoom.mockReset();
  localStorage.clear();
});

describe('the 3D replay', () => {
  it('is offered for every boss but not for other pulls', () => {
    show(replayFixture);
    render(<ReplayTab />);
    expect(button('3D')).toBeInTheDocument();

    show({ ...replayFixture, encounterId: 0 });
    expect(screen.queryByRole('button', { name: '3D' })).toBeNull();
  });

  it('says that a boss has no room when 3D is picked, until 2D or another pull is', async () => {
    show(replayFixture);
    render(<ReplayTab />);
    await userEvent.click(button('3D'));
    expect(screen.getByText('No 3D view for this boss')).toBeInTheDocument();
    expect(button('2D')).toHaveAttribute('aria-pressed', 'true');
    expect(button('Map')).toBeEnabled();

    await userEvent.click(button('2D'));
    expect(screen.queryByText('No 3D view for this boss')).toBeNull();

    await userEvent.click(button('3D'));
    show({ ...replayFixture });
    expect(screen.queryByText('No 3D view for this boss')).toBeNull();
    expect(openRoom).not.toHaveBeenCalled();
  });

  it('draws the room instead of the map until 2D is picked again', async () => {
    const room = aRoom();
    openRoom.mockResolvedValue(room);
    render(<ReplayTab />);
    expect(button('Casts')).toBeDisabled();
    await userEvent.click(button('3D'));
    await vi.waitFor(() => expect(room.render).toHaveBeenCalled());
    expect(button('Map')).toBeDisabled();
    expect(button('Grid')).toBeDisabled();
    expect(button('Casts')).toBeEnabled();

    await userEvent.click(button('2D'));
    expect(room.dispose).toHaveBeenCalledTimes(1);
    expect(button('Map')).toBeEnabled();
    expect(button('Casts')).toBeDisabled();
  });

  it('keeps the map, with a note, when the room cannot be opened, and tries again on request', async () => {
    openRoom.mockRejectedValue(new Error('no graphics'));
    render(<ReplayTab />);
    await userEvent.click(button('3D'));
    expect(await screen.findByText('3D view not available')).toBeInTheDocument();
    expect(useApp.getState().replay.view).toBe('3d');

    const { stageMap, bounds } = indexStage(inRoom, null);
    const frame = stageMap.frame ?? bounds;
    if (!frame) throw new Error('the fixture has positions');
    const [clientX, clientY] = toScreen(fitCamera(frame, W, H, STAGE_PAD_PX), 100, 200, W, H);
    await userEvent.pointer({ keys: '[MouseLeft]', target: screen.getByRole('application'), coords: { clientX, clientY } });
    expect(useApp.getState().replay.selected).toBe(1);

    const room = aRoom();
    openRoom.mockResolvedValue(room);
    await userEvent.click(button('3D'));
    await vi.waitFor(() => expect(room.render).toHaveBeenCalled());
    expect(screen.queryByText('3D view not available')).toBeNull();
  });

  describe('once open', () => {
    const frame = { minX: 60, maxX: 160, minY: 160, maxY: 260 };
    const still = (actor: number, x: number, y: number, map: number) => ({ actor, t: [0, 1_000], x: [x, x], y: [y, y], facing: [0, 0], map: [map, map] });
    const clickOn = (x: number, y: number) => {
      const [clientX, clientY] = toScreen(fitCamera(frame, W, H, STAGE_PAD_PX), x, y, W, H);
      return userEvent.pointer({ keys: '[MouseLeft]', target: screen.getByRole('application'), coords: { clientX, clientY } });
    };
    const enter = async (plateHit: () => number | null = () => null) => {
      const room = { ...aRoom(), camera: flatCamera(frame), drawPlates: () => ({ hit: plateHit }) };
      openRoom.mockImplementation(async ({ index }) => ({ ...room, index }));
      render(<ReplayTab />);
      await userEvent.click(button('3D'));
      await vi.waitFor(() => expect(room.render).toHaveBeenCalled());
    };

    it('a click on a nameplate selects its unit, not the one it covers', async () => {
      await enter(() => 10);
      await clickOn(100, 200);
      expect(useApp.getState().replay.selected).toBe(10);
    });

    it('shows the units on every floor of the room', async () => {
      show({ ...inRoom, tracks: [still(1, 100, 200, 2001), still(2, 105, 205, 2001), still(3, 130, 230, 2002)] });
      await enter();
      await vi.waitFor(() => expect(screen.queryByRole('note', { name: /on another floor/ })).toBeNull());
      await clickOn(130, 230);
      expect(useApp.getState().replay.selected).toBe(3);
    });
  });

  it('tells the room when a pull is over and whether it was a kill, but not at the end of a range', async () => {
    const room = aRoom();
    const view = vi.spyOn(room.camera, 'view');
    openRoom.mockResolvedValue(room);
    const pull = (outcome: Outcome) => useApp.setState({ view: { kind: 'fight', fightIndex: 0 }, log: { fights: [{ index: 0, outcome }] } } as never);
    const shownFall = async (time: number) => {
      room.render.mockClear();
      act(() => useApp.getState().setReplayTime(time));
      await vi.waitFor(() => expect(room.render).toHaveBeenCalled());
      const { endedForMs, isKill } = room.render.mock.lastCall![0];
      return [endedForMs, isKill, view.mock.lastCall![1]?.killIsOver];
    };
    act(() => pull('kill'));
    render(<ReplayTab />);
    await userEvent.click(button('3D'));
    await vi.waitFor(() => expect(room.render).toHaveBeenCalled());

    expect(await shownFall(inRoom.durationMs)).toEqual([Infinity, true, true]);
    expect(await shownFall(inRoom.durationMs - 5000)).toEqual([null, true, false]);

    const range = { startMs: 0, endMs: inRoom.durationMs - 1000 };
    act(() => useApp.setState({ range }));
    expect(await shownFall(inRoom.durationMs)).toEqual([null, true, false]);
    expect(useApp.getState().replay.time).toBe(range.endMs);
    act(() => useApp.setState({ range: null }));

    act(() => pull('wipe'));
    expect(await shownFall(inRoom.durationMs)).toEqual([Infinity, false, false]);
  });

  it('goes back to the map when the graphics driver takes the room away', async () => {
    const room = aRoom();
    openRoom.mockResolvedValue(room);
    render(<ReplayTab />);
    await userEvent.click(button('3D'));
    await vi.waitFor(() => expect(room.render).toHaveBeenCalled());

    act(() => openRoom.mock.calls[0][0].onLost());
    expect(await screen.findByText('3D view not available')).toBeInTheDocument();
    expect(room.dispose).toHaveBeenCalledTimes(1);
  });

  it('throws away a room that opens after the pull was switched', async () => {
    const late = aRoom();
    let finish = (_: OpenRoom) => {};
    openRoom.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    render(<ReplayTab />);
    await userEvent.click(button('3D'));
    await vi.waitFor(() => expect(openRoom).toHaveBeenCalled());

    show(replayFixture);
    await act(async () => finish(late));
    expect(openRoom.mock.calls[0][0].signal.aborted).toBe(true);
    expect(late.dispose).toHaveBeenCalledTimes(1);
    expect(late.render).not.toHaveBeenCalled();
  });

  it('changes nothing for a pull without a room when 3D is remembered', () => {
    useApp.getState().setReplayView('3d');
    show(replayFixture);
    render(<ReplayTab />);

    expect(openRoom).not.toHaveBeenCalled();
    expect(button('Map')).toBeEnabled();
    expect(screen.queryByText('No 3D view for this boss')).toBeNull();
  });
});
