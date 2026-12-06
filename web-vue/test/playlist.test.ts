// One playlist (views/PlaylistView.vue): its titles, sorting and kinds in the address, moving and taking out in
// its own order, play from a row, rename, share, delete, a smart one saved as a normal one.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { queue } from '../src/queue';
import { router } from '../src/router';
import PlaylistView from '../src/views/PlaylistView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: { teleport: true, Icon: true, FilterButton: true, SmartEditor: true, ShortDialog: true, PickBar: true, PosterCard: true,
    AskDialog: { props: ['title', 'value'], emits: ['done'], template: '<div class="ask"><button class="ok" @click="$emit(\'done\', \'Neu\')">ok</button></div>' } },
};
const ITEMS = [
  { id: 11, type: 'movie', title: 'Heat', year: 1995, duration: 10_200_000 },
  { id: 12, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 1, viewCount: 1 },
  { id: 13, type: 'movie', title: 'Ronin', year: 1998, viewOffset: 600_000, duration: 7_000_000 },
];
const md = (items: unknown[], total = items.length) => ({ MediaContainer: { totalSize: total, Metadata: items } });
const PL = { id: 5, ratingKey: '5', title: 'Abends', kind: 'manual', editable: true, leafCount: 3 };
async function open(routes: Record<string, Answer> = {}, query: Record<string, string> = {}, pl: Record<string, unknown> = PL) {
  calls = fakeServer({ 'GET /playlists/5': md([pl]), 'GET /playlists/5/items': (c: Call) => md(c.path.includes('start=') ? ITEMS.slice(Number(new URL(c.path, 'http://x').searchParams.get('start'))) : ITEMS), ...routes });
  await router.push({ path: '/playlist/5', query });
  w = mount(PlaylistView, { props: { id: '5' }, global });
  await flushPromises();
  await flushPromises();
  return w;
}
const titles = (w: VueWrapper) => w.findAll('.ep.li b').map(b => b.text());
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => { setLang('en'); localStorage.clear(); queue.items = []; session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('a playlist', () => {
  it('its titles as rows: an episode with its show and number, how far one got', async () => {
    const w = await open();
    expect(w.get('h1').text()).toContain('Abends');
    expect(titles(w)).toEqual(['Heat', 'Lost · S1E1 Pilot', 'Ronin']);
    expect(w.findAll('.ep.li .dim')[2].text()).toBe('1998 · 1 h 57 min · stopped at 10:00');
  });

  it('in its own order a title moves after its neighbour and comes out after asking', async () => {
    const w = await open({ 'PUT /playlists/5/items/13/move': {}, 'PUT /playlists/5/items/11/move': {}, 'DELETE /playlists/5/items/12': {} });
    await w.findAll('button[aria-label="Move up"]')[2].trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/playlists/5/items/13/move?after=11');
    expect(titles(w)).toEqual(['Heat', 'Ronin', 'Lost · S1E1 Pilot']);
    await w.findAll('button[aria-label="Move up"]')[1].trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/playlists/5/items/13/move?after=0');
    await w.findAll('button[aria-label="Move down"]')[1].trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/playlists/5/items/11/move?after=12');
    expect(titles(w)).toEqual(['Ronin', 'Lost · S1E1 Pilot', 'Heat']);
    await w.findAll('button[aria-label="Remove"]')[1].trigger('click');
    expect(w.get('.modal').text()).toContain('Remove “Pilot” from this playlist?');
    await button(w, 'Remove').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/playlists/5/items/12')).toBe(true);
    expect(titles(w)).toEqual(['Ronin', 'Heat']);
  });

  it('sorted otherwise or one kind only: no moving; both in the address and asked for', async () => {
    const w = await open({}, { sort: 'year:desc', type: 'movie' });
    expect(calls.find(c => c.path.startsWith('/playlists/5/items'))?.path).toBe('/playlists/5/items?kind=movie&sort=year%3Adesc&start=0&size=100');
    expect(w.find('button[aria-label="Move up"]').exists()).toBe(false);
    await w.findAll('[role=tab]').find(b => b.text() === 'All')!.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ sort: 'year:desc' });
  });

  it('▶ on a row plays on with the rows after it', async () => {
    const w = await open();
    await w.findAll('button[aria-label="Play"]')[1].trigger('click');
    await flushPromises();
    expect(calls.some(c => c.path === '/playlists/5/items?start=1&size=2')).toBe(true);
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('play'));
    expect(router.currentRoute.value.params.id).toBe('12');
    expect(queue.items.map(i => i.id)).toEqual([13]);
  });

  it('renamed, shared, deleted', async () => {
    let shared = false, title = 'Abends';
    const w = await open({
      'GET /playlists/5': () => md([{ ...PL, title, shared }]),
      'PUT /playlists/5': (c: Call) => { const b = c.body as { title?: string, shared?: boolean }; if (b.title) title = b.title; if (b.shared !== undefined) shared = b.shared; return {}; },
      'DELETE /playlists/5': {},
    });
    await button(w, 'Rename').trigger('click');
    await w.get('.ask .ok').trigger('click');
    await flushPromises();
    expect(w.get('h1').text()).toContain('Neu');
    await button(w, 'Share with everyone').trigger('click');
    await flushPromises();
    expect(button(w, 'Stop sharing').exists()).toBe(true);
    await button(w, 'Delete').trigger('click');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/playlists/5')).toBe(true);
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/playlists'));
  });

  it("someone else's: no changing it; a smart one is saved as a normal one", async () => {
    const w = await open({ 'POST /playlists/5/copy': { id: 9 } }, {}, { ...PL, kind: 'smart', smart: true, editable: false });
    expect(w.findAll('button').map(b => b.text())).not.toContain('Rename');
    expect(w.find('button[aria-label="Remove"]').exists()).toBe(false);
    await button(w, 'Save as normal playlist').trigger('click');
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/playlist/9'));
  });

  it('empty; not found', async () => {
    let w = await open({ 'GET /playlists/5/items': md([]) }, {}, { ...PL, leafCount: 0 });
    expect(w.text()).toContain('Empty. Open a movie or episode and use "Add to playlist".');
    expect(button(w, '▶ Play all').attributes('disabled')).toBeDefined();
    w.unmount();
    w = await open({ 'GET /playlists/5': md([]) });
    expect(w.get('.err').text()).toBe('Not found');
    w.unmount();
    w = await open({ 'GET /playlists/5': json({ error: 'Not yours' }, 403) });
    expect(w.get('.err').text()).toBe('Not yours');
  });
});
