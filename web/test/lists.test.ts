// The playlists (views/PlaylistsView.vue) and the watchlist (views/WatchlistView.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { queue } from '../src/queue';
import { router } from '../src/router';
import PlaylistsView from '../src/views/PlaylistsView.vue';
import WatchlistView from '../src/views/WatchlistView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const global = {
  plugins: [router],
  stubs: {
    teleport: true, SmartEditor: { template: '<div class="smart-editor"></div>' }, FilterButton: true, AdvancedFilters: true,
    PosterCard: { props: ['item', 'picked'], emits: ['pick'], template: '<div class="card" :class="{ on: picked }" @click="$emit(\'pick\', $event)">{{ item.title }}</div>' },
    PickBar: { props: ['items'], template: '<div class="pickbar">{{ items.length }}</div>' },
  },
};
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const asked = (prefix: string) => calls.filter(c => c.method === 'GET' && c.path.startsWith(prefix)).map(c => c.path);
const wait = (ms: number) => new Promise(r => setTimeout(r, ms));

beforeEach(async () => {
  setLang('en');
  localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
});
afterEach(() => vi.unstubAllGlobals());

describe('playlists', () => {
  const pl = (id: number, title: string, x: Record<string, unknown> = {}) => ({ id, ratingKey: String(id), title, kind: 'manual', leafCount: 2, duration: 5_400_000, thumbs: [], ...x });
  const PLS = { MediaContainer: { Metadata: [
    pl(1, 'Abend', { pinned: true, thumbs: ['/a', '/b', '/c', '/d'] }),
    pl(2, 'Recently added', { kind: 'default', default: true, shared: true, thumbs: ['/x'] }),
    pl(3, 'Leer', { leafCount: 0, kind: 'smart', shared: true }),
  ] } };
  async function open(path = '/playlists', more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /playlists': PLS, 'POST /playlists': { MediaContainer: { Metadata: [pl(9, 'Neu')] } },
      'GET /playlists/1/items': { MediaContainer: { Metadata: [{ id: 50, type: 'movie', title: 'Heat' }, { id: 51, type: 'movie', title: 'Up' }] } }, ...more });
    await router.push(path);
    const w = mount(PlaylistsView, { global });
    await flushPromises();
    return w;
  }

  it('as posters made of up to four, with kind, size, length, shared and on home', async () => {
    const w = await open();
    expect(asked('/playlists')).toEqual(['/playlists?sort=pinned%3Adesc%2Ctitle']);
    const cards = w.findAll('.card');
    expect(cards.map(c => c.get('.t').text())).toEqual(['Abend', 'Recently added', 'Leer']);
    expect(cards[0].findAll('.mosaic img')).toHaveLength(4);
    expect(cards[0].get('.s').text()).toBe('normal · 2 items · 1 h 30 min · on home');
    expect(cards[1].get('.s').text()).not.toContain('shared');  // the default ones are everyone's anyway
    expect(cards[2].get('.s').text()).toContain('shared');
    expect(cards[2].find('.initials').exists()).toBe(true);
    expect(cards[2].find('button.play').exists()).toBe(false);
  });

  it('filters and order go into the address and are kept for the next time', async () => {
    let w = await open();
    const [kind, owner, sort] = w.findAll('select');
    await kind.setValue('smart');
    await flushPromises();
    await owner.setValue('me');
    await flushPromises();
    await sort.setValue('title:desc');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ kind: 'smart', owner: 'me', sort: 'title:desc' });
    expect(asked('/playlists').at(-1)).toBe('/playlists?sort=title%3Adesc&kind=smart&owner=me');
    expect(localStorage.getItem('playlistsFilter')).toBe('kind=smart&owner=me&sort=title%3Adesc');
    // Opened again without them: the last ones.
    w.unmount();
    w = await open('/');
    await router.push('/playlists');
    w = mount(PlaylistsView, { global });
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ kind: 'smart', owner: 'me', sort: 'title:desc' });
  });

  it('a name typed is looked for a moment later', async () => {
    const w = await open();
    await w.get('input[type=search]').setValue('  Abe ');
    expect(asked('/playlists')).toHaveLength(1);
    await wait(350);
    await flushPromises();
    expect(asked('/playlists').at(-1)).toBe('/playlists?sort=pinned%3Adesc%2Ctitle&title=Abe');
  });

  it('as a list, kept; play starts the first and queues the rest', async () => {
    const w = await open();
    await w.findAll('select')[3].setValue('list');
    expect(localStorage.getItem('playlistsView')).toBe('list');
    expect(w.findAll('.li')).toHaveLength(3);
    await w.findAll('.li')[0].get('button').trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.name).toBe('play');
    expect(router.currentRoute.value.params.id).toBe('50');
    expect(queue.items.map(x => x.title)).toEqual(['Up']);
  });

  it('a new one: asked for its name, made, opened; a smart one opens the editor', async () => {
    const w = await open();
    await button(w, '+ New playlist').trigger('click');
    await w.get('.modal input').setValue('  Neu  ');
    await button(w, 'Create').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')?.body).toEqual({ title: 'Neu', kind: 'manual' });
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/playlist/9'));
    await button(w, '+ New smart playlist').trigger('click');
    expect(w.find('.smart-editor').exists()).toBe(true);
  });

  it('none match; an error is said', async () => {
    let w = await open('/playlists', { 'GET /playlists': { MediaContainer: { Metadata: [] } } });
    expect(w.text()).toContain('No playlists match.');
    w = await open('/playlists', { 'GET /playlists': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
  });
});

describe('the watchlist', () => {
  const ITEMS = { MediaContainer: { Metadata: [
    { id: 1, type: 'movie', title: 'Heat' }, { id: 2, type: 'show', title: 'Lost' }, { id: 3, type: 'movie', title: 'Up' }, { id: 4, type: 'movie', title: 'Alien' },
  ] } };
  async function open(query: Record<string, string> = {}, more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /api/watchlist': ITEMS, ...more });
    await router.push({ path: '/watchlist', query });
    const w = mount(WatchlistView, { global, attachTo: document.body });
    await flushPromises();
    return w;
  }

  it('a tab per kind, the order, the years, all in the address', async () => {
    const w = await open();
    expect(w.findAll('.card')).toHaveLength(4);
    expect(w.get('.count').text()).toBe('4 items');
    await button(w, 'Shows').trigger('click');
    await flushPromises();
    expect(asked('/api/watchlist').at(-1)).toBe('/api/watchlist?type=show');
    await w.get('select').setValue('title');
    await flushPromises();
    await w.get('input.year').setValue('1990');
    await w.get('input.year').trigger('change');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ type: 'show', sort: 'title', from: '1990' });
    expect(asked('/api/watchlist').at(-1)).toBe('/api/watchlist?type=show&year%3E=1990&sort=title');
    await button(w, 'All').trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query.type).toBeUndefined();
    w.unmount();
  });

  it('empty: why, by whether something is filtered', async () => {
    let w = await open({}, { 'GET /api/watchlist': { MediaContainer: { Metadata: [] } } });
    expect(w.text()).toContain('Your watchlist is empty.');
    w.unmount();
    w = await open({ type: 'episode' }, { 'GET /api/watchlist': { MediaContainer: { Metadata: [] } } });
    expect(w.text()).toContain('Nothing matches these filters.');
    w.unmount();
    w = await open({}, { 'GET /api/watchlist': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
    w.unmount();
  });

  it('titles picked one by one, a row with Shift, none with Escape', async () => {
    const w = await open();
    const cards = () => w.findAll('.card');
    await cards()[0].trigger('click');
    expect(w.get('.pickbar').text()).toBe('1');
    await cards()[2].trigger('click', { shiftKey: true });
    expect(w.get('.pickbar').text()).toBe('3');
    await cards()[1].trigger('click');
    expect(w.get('.pickbar').text()).toBe('2');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(w.find('.pickbar').exists()).toBe(false);
    w.unmount();
  });

  it('broken advanced filters in the address are ignored', async () => {
    const w = await open({ rules: '{nope' });
    expect(asked('/api/watchlist').at(-1)).toBe('/api/watchlist?');
    expect(w.findAll('.card')).toHaveLength(4);
    w.unmount();
  });
});
