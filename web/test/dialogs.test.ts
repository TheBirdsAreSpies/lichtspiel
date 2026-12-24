// "Add to …" (components/AddToDialog.vue) and "Play on …" with its remote control (components/PlayOnDialog.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import AddToDialog from '../src/components/AddToDialog.vue';
import PlayOnDialog from '../src/components/PlayOnDialog.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { stubs: { teleport: true, Icon: true,
  AskDialog: { emits: ['done'], template: '<div class="ask"><button class="ok" @click="$emit(\'done\', \'Neu\')">ok</button></div>' } } };
const HEAT = { id: 7, type: 'movie', title: 'Heat', librarySectionID: 1 } as Item;
const button = (w: VueWrapper, text: string) => w.findAll('button').find(b => b.text() === text)!;
async function mountIt(c: object, props: Record<string, unknown>, routes: Record<string, Answer>) {
  calls = fakeServer(routes);
  w = mount(c as never, { props: props as never, global });
  await flushPromises();
  return w;
}

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('add to …', () => {
  const ROUTES = {
    'GET /playlists': { MediaContainer: { Metadata: [{ id: 5, title: 'Abends' }, { id: 6, title: 'Krimis' }] } },
    'GET /library/sections/1/collections': { MediaContainer: { Metadata: [{ title: 'Al Pacino' }, { title: 'Krimi-Klassiker' }] } },
    'GET /library/metadata/7': { MediaContainer: { Metadata: [{ ...HEAT, extra: { collections: ['Al Pacino'] } }] } },
    'POST /playlists/6/items': { added: 1 },
    'PUT /library/metadata/7': {},
    'POST /playlists': { id: 9 },
  };

  it('your playlists and the collections it is not in yet; searched; one chosen, and it closes', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    const w = await mountIt(AddToDialog, { item: HEAT }, ROUTES);
    expect(w.findAll('.pick').map(b => b.text())).toEqual(['AbendsPlaylist', 'KrimisPlaylist', 'Krimi-KlassikerCollection']);
    await w.get('input[type=search]').setValue('KRIMI');
    expect(w.findAll('.pick')).toHaveLength(2);
    await w.findAll('.pick')[1].trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ method: 'PUT', body: { collections: ['Al Pacino', 'Krimi-Klassiker'] } });
    expect(w.get('.ok-msg').text()).toBe('Added to Krimi-Klassiker');
    expect(w.emitted('changed')).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(900);
    expect(w.emitted('close')).toHaveLength(1);
  });

  it('a new playlist with it; someone else gets no collections', async () => {
    session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
    const w = await mountIt(AddToDialog, { item: HEAT }, ROUTES);
    expect(calls.map(c => c.path)).toEqual(['/playlists?kind=manual&owner=me&sort=title']);
    expect(w.findAll('button').map(b => b.text())).not.toContain('New collection…');
    await button(w, 'New playlist…').trigger('click');
    await w.get('.ask .ok').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.body).toEqual({ title: 'Neu', kind: 'manual', ids: [7] });
    expect(w.get('.ok-msg').text()).toBe('Added to Neu');
  });

  it('a playlist it is in already says so; a refusal is shown', async () => {
    const w = await mountIt(AddToDialog, { item: HEAT }, { ...ROUTES, 'POST /playlists/5/items': { added: 0 }, 'POST /playlists/6/items': json({ error: 'Not yours' }, 403) });
    await w.findAll('.pick')[0].trigger('click');
    await flushPromises();
    expect(w.get('.ok-msg').text()).toBe('Already in that playlist');
    w.unmount();
    const v = await mountIt(AddToDialog, { item: HEAT }, { ...ROUTES, 'POST /playlists/6/items': json({ error: 'Not yours' }, 403) });
    await v.findAll('.pick')[1].trigger('click');
    await flushPromises();
    expect(v.get('.err').text()).toBe('Not yours');
  });
});

describe('play on …', () => {
  const PLAYERS = { players: [{ id: 'tv/1', name: 'Fire TV', product: 'Lichtspiel', user: 'anna', mine: true, playing: 'Ronin' }, { id: 'pc', name: 'Laptop', product: 'Lichtspiel', user: 'ben', mine: false }] };

  it("the open apps; a show starts at its first episode not watched, then it is the device's remote", async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const w = await mountIt(PlayOnDialog, { item: { id: 30, type: 'show', title: 'Lost' } }, {
      'GET /api/players': PLAYERS,
      'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [{ id: 31, viewCount: 1 }, { id: 32 }, { id: 33 }] } },
      'POST /api/players/pc/play': {},
      'GET /api/players/pc': { online: true, state: { title: 'Lost', subtitle: 'S1 · E2', position: 60_000, duration: 2_600_000, paused: false, volume: 80 } },
      'POST /api/players/pc/command': {},
    });
    expect(w.findAll('.po-device').map(d => d.get('.menu-row').text())).toEqual(["Fire TV Lichtspielplays “Ronin”", "Laptop Lichtspiel · ben"]);
    await w.findAll('.po-device')[1].get('.menu-row').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')).toMatchObject({ path: '/api/players/pc/play', body: { item: 32 } });
    expect(toastState.text).toBe('Playing on Laptop');
    expect(w.get('.remote h3').text()).toBe('Lost');
    expect(w.get('.times').text()).toBe('1:00-42:20');
    // A skip shows at once and holds while the device still reports the old place.
    await button(w, '30 ↻').trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ path: '/api/players/pc/command', body: { action: 'skip', value: 30000 } });
    await vi.advanceTimersByTimeAsync(1000);
    await flushPromises();
    expect(calls.filter(c => c.path === '/api/players/pc').length).toBeGreaterThan(1);
    expect(w.get('.times').text().startsWith('1:3')).toBe(true);
    await button(w, 'Back').trigger('click');
    const n = calls.length;
    await vi.advanceTimersByTimeAsync(5000);
    expect(calls).toHaveLength(n);
  });

  it('no device open; a device gone away', async () => {
    let w = await mountIt(PlayOnDialog, { item: HEAT }, { 'GET /api/players': { players: [] } });
    expect(w.text()).toContain('No other device found.');
    w.unmount();
    w = await mountIt(PlayOnDialog, {}, { 'GET /api/players': PLAYERS, 'GET /api/players/tv%2F1': { online: false, state: null } });
    expect(w.findAll('.po-device button')).toHaveLength(2);  // (no extra "Remote control": without a title the row is the remote)
    await w.findAll('.po-device')[0].get('.menu-row').trigger('click');
    await flushPromises();
    expect(w.text()).toContain('Fire TV is not reachable any more.');
  });

  it('the remote: pause, a place and the volume held while the device catches up, the next episode, stop', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    let st = { title: 'Lost', position: 60_000, duration: 2_600_000, paused: false, volume: 80, next: 'Tabula Rasa' };
    let fail = false;
    const w = await mountIt(PlayOnDialog, { item: HEAT }, {
      'GET /api/players': PLAYERS,
      'GET /api/players/tv%2F1': () => ({ online: true, state: { ...st } }),
      'POST /api/players/tv%2F1/command': () => fail ? json({ error: 'The device did not answer' }, 502) : {},
    });
    // Beside a device that plays something: its remote, without starting the title there.
    await button(w, 'Remote control').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.path.endsWith('/play'))).toBe(false);
    expect(w.get('.remote h3').text()).toBe('Lost');
    const sent = () => calls.filter(c => c.method === 'POST').map(c => c.body);
    await w.get('button.primary.big').trigger('click');
    await flushPromises();
    expect(w.get('button.primary.big').attributes('title')).toBe('Play');
    // Dragging the place shows it; letting go sends it.
    const [pos, vol] = w.findAll('input[type=range]');
    (pos.element as HTMLInputElement).value = '1200000';
    await pos.trigger('input');
    expect(w.get('.times').text()).toBe('20:00-23:20');
    await pos.trigger('change');
    (vol.element as HTMLInputElement).value = '30';
    await vol.trigger('input');
    expect(w.get('.po-vol-n').text()).toBe('30');
    await vol.trigger('change');
    await flushPromises();
    expect(sent()).toEqual([{ action: 'toggle' }, { action: 'seek', value: 1200000 }, { action: 'volume', value: 30 }]);
    // The device still says the old place and volume: what was sent stays (paused, so the place does not run on).
    st = { ...st, paused: true };
    await vi.advanceTimersByTimeAsync(1000);
    await flushPromises();
    expect(w.get('.times').text()).toBe('20:00-23:20');
    expect(w.get('.po-vol-n').text()).toBe('30');
    await button(w, '↺ 10').trigger('click');
    await button(w, '⏭ Next: Tabula Rasa').trigger('click');
    fail = true;
    await button(w, '■ Stop').trigger('click');
    await flushPromises();
    expect(sent().slice(3)).toEqual([{ action: 'skip', value: -10000 }, { action: 'next' }, { action: 'stop' }]);
    expect(toastState.text).toBe('The device did not answer');
  });

  it('the list not loaded, a show with nothing in it, a start that fails, the device not answering', async () => {
    let w = await mountIt(PlayOnDialog, { item: HEAT }, { 'GET /api/players': json({ error: 'Server down' }, 500) });
    expect(w.get('.err').text()).toBe('Server down');
    w.unmount();
    w = await mountIt(PlayOnDialog, { item: { id: 40, type: 'season', title: 'Season 9' } }, {
      'GET /api/players': PLAYERS, 'GET /library/metadata/40/allLeaves': { MediaContainer: { Metadata: [] } },
    });
    await w.findAll('.po-device')[1].get('.menu-row').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Nothing to play');
    expect(w.find('.remote').exists()).toBe(false);
    w.unmount();
    w = await mountIt(PlayOnDialog, { item: HEAT }, {
      'GET /api/players': PLAYERS, 'POST /api/players/pc/play': json({ error: 'Laptop is busy' }, 409),
      'GET /api/players/tv%2F1': json({ error: 'No such device' }, 404),
    });
    await w.findAll('.po-device')[1].get('.menu-row').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Laptop is busy');
    await button(w, 'Remote control').trigger('click');
    await flushPromises();
    expect(w.get('.err').text()).toBe('No such device');
  });
});
