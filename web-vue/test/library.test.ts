// A library (views/LibraryView.vue): the first page, sorting and filters in the address and kept for the next
// visit, the kind of title of a show library, the letters, the tabs, the collections.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import LibraryView from '../src/views/LibraryView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: {
    teleport: true, FilterButton: true, AdvancedFilters: true, RandomPick: true, ShortDialog: true, PickBar: true, Icon: true,
    PosterRow: { props: ['title', 'items'], template: '<section class="prow">{{ title }}</section>' },
    PosterCard: { props: ['item'], template: '<div class="card">{{ item.title }}</div>' },
  },
};
const page = (n: number, total: number, start = 0) => ({ MediaContainer: { totalSize: total, Metadata: Array.from({ length: n }, (_, i) => ({ id: start + i + 1, type: 'movie', title: 'T' + (start + i + 1) })) } });
const allAsked = () => calls.filter(c => c.path.startsWith('/library/sections/1/all')).map(c => decodeURIComponent(c.path.split('?')[1]));
async function open(query: Record<string, string> = {}, more: Record<string, Answer> = {}, id = '1') {
  calls = fakeServer({ 'GET /library/sections/1/all': page(3, 3), 'GET /library/sections/2/all': page(2, 2), ...more });
  await router.push({ path: '/library/' + id, query });
  w = mount(LibraryView, { props: { id }, global });
  await flushPromises();
  await flushPromises();
  return w;
}

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('a library', () => {
  it('the first page, sorted by title, with how many there are', async () => {
    const w = await open();
    expect(allAsked()).toEqual(['sort=title:asc&start=0&size=60']);
    expect(w.findAll('.card').map(c => c.text())).toEqual(['T1', 'T2', 'T3']);
    expect(w.get('.count').text()).toBe('3 items');
  });

  it('another order is asked for and kept for the next visit; the arrow turns it', async () => {
    let w = await open();
    await w.get('select[aria-label="Sort"]').setValue('year');
    await flushPromises();
    expect(allAsked().at(-1)).toBe('sort=year:desc&start=0&size=60');
    await w.get('button.dirbtn').trigger('click');
    await flushPromises();
    expect(allAsked().at(-1)).toBe('sort=year:asc&start=0&size=60');
    expect(JSON.parse(localStorage.getItem('vue-lib:1')!).sort).toBe('year:asc');
    w.unmount();
    w = await open();
    expect(allAsked()).toEqual(['sort=year:asc&start=0&size=60']);
  });

  it('an old or unknown kept order becomes one that exists', async () => {
    localStorage.setItem('vue-lib:1', JSON.stringify({ sort: 'rating:desc' }));
    await open();
    expect(allAsked()).toEqual(['sort=critic_rating:desc&start=0&size=60']);
    w!.unmount();
    localStorage.setItem('vue-lib:1', JSON.stringify({ sort: 'nonsense:desc' }));
    await open();
    expect(allAsked()).toEqual(['sort=title:asc&start=0&size=60']);
  });

  it('filters from the address are asked for, kept, and come back on the next visit', async () => {
    let w = await open({ 'f.genre': 'Drama', from: '1990', container: 'mkv' });
    expect(allAsked()).toEqual(['genre=Drama&year>=1990&container=mkv&sort=title:asc&start=0&size=60']);
    await w.get('input.year').setValue('1980');
    await w.get('input.year').trigger('change');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.genre': 'Drama', from: '1980', container: 'mkv' });
    w.unmount();
    w = await open();
    expect(router.currentRoute.value.query).toEqual({ from: '1980', container: 'mkv', 'f.genre': 'Drama' });
    expect(allAsked().at(-1)).toContain('genre=Drama');
  });

  it('an older "unwatched" tick comes back as the filter of its kind of library', async () => {
    localStorage.setItem('vue-lib:2', JSON.stringify({ unwatched: true }));
    await open({}, {}, '2');
    expect(router.currentRoute.value.query).toEqual({ 'f.unwatched_leaves': 'true' });
  });

  it('a show library listing episodes: sorted by show, its own filters', async () => {
    const w = await open({ 'f.genre': 'Drama' }, {}, '2');
    await w.get('select[aria-label="Show"]').setValue('episode');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ type: 'episode' });
    const asked = calls.filter(c => c.path.startsWith('/library/sections/2/all')).map(c => decodeURIComponent(c.path.split('?')[1]));
    expect(asked.at(-1)).toBe('type=episode&sort=episode_order:asc&start=0&size=60');
    expect(w.findAll('select[aria-label="Sort"] option').map(o => o.text())[0]).toBe('TV show');
  });

  it('the letters at the side for a long list sorted by title, Ä behind Z under one button', async () => {
    const w = await open({}, {
      'GET /library/sections/1/all': page(60, 100),
      'GET /library/sections/1/firstCharacter': { MediaContainer: { Directory: [{ key: 'A', size: 60 }, { key: 'Z', size: 30 }, { key: 'A', size: 10, start: 90, end: 100 }] } },
    });
    expect(w.findAll('.letters button').map(b => b.text())).toEqual(['A', 'Z']);
    expect(w.get('.count').text()).toBe('100 items');
  });

  it('no letters when sorted otherwise or short', async () => {
    localStorage.setItem('vue-lib:1', JSON.stringify({ sort: 'year:desc' }));
    await open({}, { 'GET /library/sections/1/all': page(60, 100) });
    expect(calls.some(c => c.path.includes('firstCharacter'))).toBe(false);
  });

  it('nothing found; the server down; a library not there', async () => {
    let w = await open({}, { 'GET /library/sections/1/all': page(0, 0) });
    expect(w.text()).toContain('Nothing found.');
    w.unmount();
    w = await open({}, { 'GET /library/sections/1/all': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
    w.unmount();
    w = await open({}, {}, '9');
    expect(w.text()).toContain('Library not found.');
  });

  it('scanning on request (owner)', async () => {
    const w = await open({}, { 'POST /library/sections/1/refresh': {}, 'GET /api/metadata/status': { queued: 0, done: 0 } });
    await w.findAll('button').find(b => b.text() === 'Scan now')!.trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'POST' && c.path === '/library/sections/1/refresh')).toBe(true);
    expect(toastState.text).toBe('Scanning Filme');
  });

  it('the collections: from lists first, watched ones last when hidden, one opens as the library filtered to it', async () => {
    const w = await open({ tab: 'collections' }, { 'GET /library/sections/1/collections': { MediaContainer: { Metadata: [
      { title: 'Alien', childCount: 4, viewedLeafCount: 4 }, { title: 'Bond', childCount: 25, viewedLeafCount: 3 }, { title: 'IMDb Top', childCount: 250, smart: true },
    ] } }, 'PUT /library/sections/1/collections/home': {} });
    expect(allAsked()).toEqual([]);
    expect(w.findAll('a.card').map(a => a.get('.t').text())).toEqual(['IMDb Top', 'Alien', 'Bond']);
    await w.get('label.chk input').setValue(true);
    expect(w.findAll('a.card').map(a => a.get('.t').text())).toEqual(['IMDb Top', 'Bond', 'Alien']);
    expect(w.findAll('a.card')[1].get('.s').text()).toBe('22 of 25 not seen');
    await w.findAll('a.card')[1].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ collection: 'Bond' });
    await flushPromises();
    expect(allAsked().at(-1)).toBe('collection=Bond&sort=title:asc&start=0&size=60');
    await w.findAll('button').find(b => b.text() === 'Show on home')!.trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PUT')?.body).toEqual({ title: 'Bond', on: true });
    expect(w.findAll('button').some(b => b.text() === 'Remove from home')).toBe(true);
  });

  it('the other tabs: recommended rows, playlists, categories', async () => {
    let w = await open({ tab: 'recommended' }, { 'GET /hubs/sections/1': { MediaContainer: { Hub: [{ hubIdentifier: 'x', title: 'Top', Metadata: [] }] } } });
    expect(w.findAll('.prow').map(r => r.text())).toEqual(['Top']);
    w.unmount();
    w = await open({ tab: 'categories' }, { 'GET /library/sections/1/categories': { MediaContainer: { Metadata: [] } } });
    expect(w.text()).toContain('No categories yet.');
    w.unmount();
    w = await open({ tab: 'playlists' }, { 'GET /playlists': { MediaContainer: { Metadata: [] } } });
    expect(calls.at(-1)?.path).toBe('/playlists?section=1&sort=title');
    expect(w.text()).toContain('No playlists with anything from this library yet.');
  });
});
