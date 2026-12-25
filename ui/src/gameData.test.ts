import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const MAP_ART = { maps: { '2608': { zone: 16915, floor: 2, raid: true, minX: 265, maxX: 885, minY: -802.5, maxY: 127.5 } }, pins: { '3420': { uiMapId: 2609, u: 0.546, v: 0.724 } } };

const json = (body: string) => new Response(body, { status: 200, headers: { 'content-type': 'application/json' } });

describe('game data tables', () => {
  beforeEach(() => {
    vi.resetModules();
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('loads the map art table once and retries a missing one', async () => {
    let mapArtAvailable = false;
    const requested: string[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        requested.push(url);
        if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1}');
        if (url.includes('map-art.json')) return mapArtAvailable ? json(JSON.stringify(MAP_ART)) : new Response('', { status: 404 });
        return new Response('', { status: 404 });
      }),
    );
    const { loadIconTables, iconTables } = await import('./gameData');
    const mapArtRequests = () => requested.filter((url) => url.includes('map-art.json')).length;

    loadIconTables();
    await vi.waitFor(() => expect(mapArtRequests()).toBe(1));
    await vi.advanceTimersByTimeAsync(1);
    expect(iconTables().mapArt).toBeNull();

    loadIconTables();
    await vi.advanceTimersByTimeAsync(1);
    expect(mapArtRequests(), 'not asked again before the retry delay').toBe(1);

    mapArtAvailable = true;
    await vi.advanceTimersByTimeAsync(30_000);
    loadIconTables();
    await vi.waitFor(() => expect(iconTables().mapArt).toEqual(MAP_ART));

    loadIconTables();
    await vi.advanceTimersByTimeAsync(1);
    expect(mapArtRequests(), 'a loaded table is kept').toBe(2);
  });

  describe('raid maps', () => {
    const RAID_MAPS = { build: '1.60.1.71619', maps: { '2981': [{ file: 7268900, minX: -5333.33, maxX: -4800, minY: 4800, maxY: 5333.33 }] }, rooms: {} };

    const load = async (raidMaps: () => Response) => {
      const requested: string[] = [];
      vi.stubGlobal(
        'fetch',
        vi.fn(async (url: string) => {
          requested.push(url);
          if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1}');
          if (url.includes('map-art.json')) return json(JSON.stringify(MAP_ART));
          return url.includes('raid-maps/') ? raidMaps() : new Response('', { status: 404 });
        }),
      );
      const { iconTables, subscribeIconTables, loadIconTables } = await import('./gameData');
      const { setCurrentLog } = await import('./currentGame');
      subscribeIconTables(() => {});
      loadIconTables();
      await vi.waitFor(() => expect(iconTables().mapArt).toEqual(MAP_ART));
      return { iconTables, setCurrentLog, asked: () => requested.some((url) => url.includes('raid-maps/')) };
    };

    it('load once a log turns out to be from Forever and stay out of a retail log', async () => {
      const { iconTables, setCurrentLog, asked } = await load(() => json(JSON.stringify(RAID_MAPS)));
      expect(asked()).toBe(false);

      setCurrentLog({ dataGame: 'forever' });
      await vi.waitFor(() => expect(iconTables().raidMaps).toEqual(RAID_MAPS));

      setCurrentLog({ dataGame: 'retail' });
      expect(iconTables().raidMaps).toBeNull();
    });

    it('may be missing from a build', async () => {
      const { iconTables, setCurrentLog, asked } = await load(() => new Response('', { status: 404 }));
      setCurrentLog({ dataGame: 'forever' });
      await vi.waitFor(() => expect(asked()).toBe(true));
      await vi.advanceTimersByTimeAsync(1);

      expect(iconTables().raidMaps).toBeNull();
      expect(iconTables().mapArt).toEqual(MAP_ART);
    });
  });

  it('a room needs the encounter and its raid', async () => {
    const { roomOf } = await import('./gameData');
    const room = { file: '3347.room', raid: 2981, centre: [-5034, 5041] as [number, number], floor: 1042, radius: 110 };
    const table = { builds: {}, rooms: { '3347': room }, masks: [] };

    expect(roomOf(table, { encounterId: 3347, instanceId: 2981 })).toBe(room);
    expect(roomOf(table, { encounterId: 3347, instanceId: 409 })).toBeNull();
    expect(roomOf(table, { encounterId: 1, instanceId: 2981 })).toBeNull();
    expect(roomOf(null, { encounterId: 3347, instanceId: 2981 })).toBeNull();
  });

  it('asks for no Forever table when the export has none', async () => {
    const requested: string[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        requested.push(url);
        if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1}');
        return json('{}');
      }),
    );
    const { spellClassesJson } = await import('./gameData');

    expect(await spellClassesJson('forever')).toBeNull();
    expect(requested.filter((url) => url.includes('forever/'))).toEqual([]);
  });

  it('reads the Forever tables from their own directory', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1,"forever":{"build":"1.60.1.71037","spellIcons":1,"channelSpells":1,"spellClasses":1}}');
        if (url.includes('forever/spell-classes.json')) return json('forever classes');
        if (url.includes('spell-classes.json')) return json('retail classes');
        return new Response('', { status: 404 });
      }),
    );
    const { spellClassesJson } = await import('./gameData');

    expect(await spellClassesJson('forever')).toBe('forever classes');
    expect(await spellClassesJson('retail')).toBe('retail classes');
  });

  it('shows the spell icons of the game of the open log', async () => {
    const icons = (name: string) => json(JSON.stringify({ ids: [5487], icons: [0], names: [name] }));
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1,"forever":{"build":"1.60.1.71037","spellIcons":1,"channelSpells":1,"spellClasses":1}}');
        if (url.includes('forever/spell-icons.json')) return icons('ability_racial_bearform');
        if (url.includes('spell-icons.json')) return icons('retail_icon');
        return new Response('', { status: 404 });
      }),
    );
    const { setCurrentLog } = await import('./currentGame');
    const { iconTables, loadIconTables, spellIconName, subscribeIconTables } = await import('./gameData');
    const bearForm = () => {
      const spells = iconTables().spells;
      return spells && spellIconName(spells, 5487);
    };
    const notified = vi.fn();
    subscribeIconTables(notified);

    setCurrentLog({ dataGame: 'forever' });
    loadIconTables();
    await vi.waitFor(() => expect(bearForm()).toBe('ability_racial_bearform'));

    notified.mockClear();
    setCurrentLog({ dataGame: 'retail' });
    expect(notified).toHaveBeenCalled();
    await vi.waitFor(() => expect(bearForm()).toBe('retail_icon'));

    setCurrentLog({ dataGame: 'forever' });
    expect(bearForm(), 'a loaded table is shown again at once').toBe('ability_racial_bearform');
  });

  it('leaves the icons alone when a refreshed log keeps its game data', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('', { status: 404 })));
    const { setCurrentLog } = await import('./currentGame');
    const { iconTables, subscribeIconTables } = await import('./gameData');
    setCurrentLog({ dataGame: 'forever' });
    const shown = iconTables();
    const notified = vi.fn();
    subscribeIconTables(notified);

    setCurrentLog({ dataGame: 'forever' });

    expect(notified).not.toHaveBeenCalled();
    expect(iconTables()).toBe(shown);
  });
  describe('setup tables', () => {
    const FOREVER = '"forever":{"build":"1.60.1.71037","spellIcons":1,"channelSpells":1,"spellClasses":1}';
    const stubTables = (manifest: string, files: Record<string, unknown>) => {
      const requested: string[] = [];
      vi.stubGlobal(
        'fetch',
        vi.fn(async (url: string) => {
          requested.push(url);
          if (url.includes('manifest.json')) return json(manifest);
          const file = Object.keys(files).find((name) => url.includes(name));
          return file ? json(JSON.stringify(files[file])) : new Response('', { status: 404 });
        }),
      );
      return requested;
    };

    it('reads the item table from its parallel arrays', async () => {
      stubTables('{"fetchedUnixMs":1,"items":2}', {
        'items.json': { ids: [19019, 212000], names: ['Thunderfury', 'Plain Cloak'], quality: [5, 2], icons: [0, -1], iconNames: ['inv_sword_39'] },
      });
      const { itemTable } = await import('./gameData');

      const items = await itemTable('retail');

      expect(items?.get(19019)).toEqual({ name: 'Thunderfury', quality: 5, icon: 'inv_sword_39' });
      expect(items?.get(212000)?.icon).toBeNull();
    });

    it('reads enchant tiers, where 0 means none', async () => {
      stubTables('{"fetchedUnixMs":1,"enchants":2}', { 'enchants.json': { ids: [7364, 7000], names: ['Authority of Fiery Resolve', 'Old Enchant'], tiers: [3, 0] } });
      const { enchantTable } = await import('./gameData');

      const enchants = await enchantTable('retail');

      expect(enchants?.get(7364)).toEqual({ name: 'Authority of Fiery Resolve', tier: 3 });
      expect(enchants?.get(7000)?.tier).toBeNull();
    });

    it('resolves talent layout icons and keeps the layouts by key', async () => {
      stubTables('{"fetchedUnixMs":1,"talentLayouts":1}', {
        'talent-layouts.json': {
          layouts: {
            '577': {
              trees: [{ id: 1, name: 'Havoc', nodes: [{ id: 9, col: 1.5, row: 2, kind: 'choice', entries: [{ id: 5, name: 'Blind Fury', icon: 0, maxRank: 1 }, { id: 6, name: 'Other', icon: -1, maxRank: 1 }] }], edges: [[9, 10]] }],
              hero: [],
            },
          },
          iconNames: ['ability_demonhunter_eyebeam'],
        },
      });
      const { talentLayouts } = await import('./gameData');

      const layouts = await talentLayouts('retail');

      const [first, second] = layouts?.['577'].trees[0].nodes[0].entries ?? [];
      expect(first.icon).toBe('ability_demonhunter_eyebeam');
      expect(second.icon).toBeNull();
      expect(layouts?.['577'].trees[0].edges).toEqual([[9, 10]]);
    });

    it('is absent without a manifest entry, and a Forever table without a Forever export', async () => {
      const requested = stubTables(`{"fetchedUnixMs":1,${FOREVER}}`, { 'items.json': { ids: [], names: [], quality: [], icons: [], iconNames: [] } });
      const { itemTable, enchantTable, talentLayouts } = await import('./gameData');

      expect(await itemTable('retail')).toBeNull();
      expect(await enchantTable('forever')).toBeNull();
      expect(await talentLayouts('retail')).toBeNull();
      expect(requested.filter((url) => !url.includes('manifest.json'))).toEqual([]);
    });

    it('loads Forever tables from their own directory and caches a loaded table', async () => {
      const requested = stubTables(`{"fetchedUnixMs":1,"items":1,"forever":{"build":"1","spellIcons":1,"channelSpells":1,"spellClasses":1,"items":1}}`, {
        'forever/items.json': { ids: [1], names: ['Forever Sword'], quality: [3], icons: [-1], iconNames: [] },
      });
      const { itemTable } = await import('./gameData');

      expect((await itemTable('forever'))?.get(1)?.name).toBe('Forever Sword');
      await itemTable('forever');

      expect(requested.filter((url) => url.includes('forever/items.json'))).toHaveLength(1);
    });

    it('asks again after a failed fetch', async () => {
      let up = false;
      vi.stubGlobal(
        'fetch',
        vi.fn(async (url: string) => {
          if (url.includes('manifest.json')) return json('{"fetchedUnixMs":1,"enchants":1}');
          return up ? json('{"ids":[1],"names":["A"],"tiers":[1]}') : new Response('', { status: 500 });
        }),
      );
      const { enchantTable } = await import('./gameData');

      await expect(enchantTable('retail')).rejects.toThrow();
      up = true;

      expect((await enchantTable('retail'))?.get(1)?.name).toBe('A');
    });
  });
});
