// A library (views/LibraryView.vue): the first page, sorting and filters in the address and kept for the next
// visit, the kind of title of a show library, the letters, the tabs, the collections; filter chips, the advanced
// filters, the title search, the dice, selecting posters, a letter's page, failures said.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { activity } from '../src/activity';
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
    PosterCard: { name: 'PosterCard', props: ['item', 'picked'], emits: ['pick', 'changed'], template: '<div class="card">{{ item.title }}</div>' },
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

describe('a library: choosing and finding', () => {
  const card = (w: VueWrapper, n: number) => w.findAllComponents({ name: 'PosterCard' })[n];

  it('a filter chip takes its filter off; with two or more "Clear filters" takes all but the kind of title', async () => {
    const w = await open({ 'f.genre': 'Drama', 'f.year': '1999', type: 'episode', from: '1990' }, {}, '2');
    expect(w.findAll('.chips .chip')).toHaveLength(2);
    await w.findAll('.chips .chip')[0].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.year': '1999', type: 'episode', from: '1990' });
    expect(w.findAll('.chips button').some(b => b.text() === 'Clear filters')).toBe(false);
    await router.replace({ query: { 'f.year': '1999', 'f.genre': 'Drama', type: 'episode', from: '1990' } });
    await flushPromises();
    await w.findAll('.chips button').find(b => b.text() === 'Clear filters')!.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ type: 'episode' });
  });

  it('the advanced filters: applied into the address and asked for, "any" kept, none takes them off', async () => {
    const w = await open({ 'f.genre': 'Drama' });
    const rules = [{ field: 'year', op: '>', value: '2000' }];
    expect(w.findComponent({ name: 'AdvancedFilters' }).exists()).toBe(false);
    w.findComponent({ name: 'FilterButton' }).vm.$emit('advanced');
    await flushPromises();
    w.findComponent({ name: 'AdvancedFilters' }).vm.$emit('apply', rules, true);
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.genre': 'Drama', rules: JSON.stringify(rules), rmatch: 'any' });
    expect(allAsked().at(-1)).toBe(`genre=Drama&rules=${JSON.stringify(rules)}&rmatch=any&sort=title:asc&start=0&size=60`);
    expect(w.findComponent({ name: 'AdvancedFilters' }).exists()).toBe(false);
    expect(w.findAll('.chips .chip').map(c => c.text())).toContain('Advanced filters (1)');
    await w.findAll('.chips .chip').find(c => c.text() === 'Advanced filters (1)')!.trigger('click');
    w.findComponent({ name: 'AdvancedFilters' }).vm.$emit('apply', [], false);
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.genre': 'Drama' });
    // A broken address is no rules at all.
    await router.replace({ query: { rules: '[nope' } });
    await flushPromises();
    expect(allAsked().at(-1)).toBe('sort=title:asc&start=0&size=60');
  });

  it('filtering by title waits for a pause in typing, then asks once', async () => {
    const w = await open();
    const before = allAsked().length;
    await w.get('input.title-q').setValue('al');
    await w.get('input.title-q').setValue('alien ');
    await new Promise(r => setTimeout(r, 100));
    expect(allAsked()).toHaveLength(before);
    await new Promise(r => setTimeout(r, 300));
    await flushPromises();
    expect(allAsked().slice(before)).toEqual(['q=alien&sort=title:asc&start=0&size=60']);
  });

  it('the dice picks one title at random from what the filters leave, and again on request', async () => {
    vi.spyOn(Math, 'random').mockReturnValue(0.5);
    const w = await open({ 'f.genre': 'Drama' });
    await w.get('button[aria-label="Pick one at random"]').trigger('click');
    await flushPromises();
    expect(allAsked().at(-1)).toBe('genre=Drama&sort=title:asc&start=1&size=1');
    const pick = w.findComponent({ name: 'RandomPick' });
    expect((pick.props('item') as { title: string }).title).toBe('T1');
    pick.vm.$emit('again');
    await flushPromises();
    expect(allAsked().filter(a => a.endsWith('size=1'))).toHaveLength(2);
    w.findComponent({ name: 'RandomPick' }).vm.$emit('close');
    await flushPromises();
    expect(w.findComponent({ name: 'RandomPick' }).exists()).toBe(false);
    vi.restoreAllMocks();
  });

  it('selecting posters: one by one, a run with Shift, all, Escape clears; a changed one is read again where it is', async () => {
    const w = await open({}, { 'GET /library/metadata/2': { MediaContainer: { Metadata: [{ id: 2, type: 'movie', title: 'T2 neu' }] } } });
    const picked = () => (w.findComponent({ name: 'PickBar' }).exists() ? (w.findComponent({ name: 'PickBar' }).props('items') as { id: number }[]).map(i => i.id) : []);
    card(w, 0).vm.$emit('pick', new MouseEvent('click'));
    await flushPromises();
    expect(picked()).toEqual([1]);
    card(w, 2).vm.$emit('pick', new MouseEvent('click', { shiftKey: true }));
    await flushPromises();
    expect(picked()).toEqual([1, 2, 3]);
    card(w, 1).vm.$emit('pick', new MouseEvent('click'));
    await flushPromises();
    expect(picked()).toEqual([1, 3]);
    expect(card(w, 1).props('picked')).toBe(false);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(picked()).toEqual([]);
    card(w, 0).vm.$emit('pick', new MouseEvent('click'));
    await flushPromises();
    w.findComponent({ name: 'PickBar' }).vm.$emit('all');
    await flushPromises();
    expect(picked()).toEqual([1, 2, 3]);
    // Changed by its menu: only that title is asked for again.
    const before = allAsked().length;
    card(w, 1).vm.$emit('changed', 2);
    await flushPromises();
    expect(w.findAll('.card').map(c => c.text())).toEqual(['T1', 'T2 neu', 'T3']);
    expect(allAsked()).toHaveLength(before);
    // Changed without saying which (merged): the whole list again, the selection gone.
    (w.findComponent({ name: 'PickBar' }).props('changed') as (ids: number[]) => void)([]);
    await flushPromises();
    expect(allAsked()).toHaveLength(before + 1);
    expect(picked()).toEqual([]);
  });

  it('a click on a letter loads the page where its titles begin and lights it', async () => {
    vi.stubGlobal('scrollTo', vi.fn());
    const w = await open({}, {
      'GET /library/sections/1/all': (c: Call) => { const start = Number(new URLSearchParams(c.path.split('?')[1]).get('start')); return page(Math.min(60, 100 - start), 100, start); },
      'GET /library/sections/1/firstCharacter': { MediaContainer: { Directory: [{ key: 'A', size: 70 }, { key: 'Z', size: 30 }] } },
    });
    await w.findAll('.letters button')[1].trigger('click');
    await flushPromises();
    expect(allAsked().at(-1)).toBe('sort=title:asc&start=60&size=60');
    expect(w.get('.letters button.on').text()).toBe('Z');
    expect(w.findAll('.card').at(-1)!.text()).toBe('T100');
  });

  it('back from a tab to the titles brings the kept filters; categories and playlists with their pictures', async () => {
    localStorage.setItem('vue-lib:1', JSON.stringify({ filters: { genre: 'Drama' } }));
    let w = await open({ tab: 'categories' }, { 'GET /library/sections/1/categories': { MediaContainer: { Metadata: [{ title: 'Krimi', art: '/a.jpg', childCount: 12 }, { title: 'Western', childCount: 1 }] } } });
    expect(w.findAll('.cat').map(c => c.text())).toEqual(['Krimi12 items', 'Western1 items']);
    expect(w.findAll('.cat img')).toHaveLength(1);
    await w.findAll('.tabs button').find(b => b.text() === 'Library')!.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.genre': 'Drama' });
    await router.replace({ query: { tab: 'categories' } });
    await flushPromises();
    await w.findAll('.cat')[0].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ 'f.genre': 'Krimi' });
    w.unmount();
    w = await open({ tab: 'playlists' }, { 'GET /playlists': { MediaContainer: { Metadata: [
      { id: 7, title: 'Abend', leafCount: 3, duration: 5400000, thumbs: ['/p.jpg'] }, { id: 8, title: 'Neu', smart: true, leafCount: 0 },
    ] } } });
    const rows = w.findAll('.list .li');
    expect(rows.map(r => r.get('.dim').text())).toEqual(['Playlist · 3 items · 1 h 30 min', 'Smart playlist · 0 items']);
    expect(rows[0].find('img').exists()).toBe(true);
    expect(rows[1].get('.initials').text()).toBe('♪');
    expect(rows[0].get('a').attributes('href')).toBe('#/playlist/7');
  });

  it('a scan or a home row that fails says why', async () => {
    let w = await open({}, { 'POST /library/sections/1/refresh': json({ error: 'Already scanning' }, 409) });
    await w.findAll('button').find(b => b.text() === 'Scan now')!.trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Already scanning');
    w.unmount();
    w = await open({ collection: 'Bond' }, {
      'GET /library/sections/1/collections': { MediaContainer: { Metadata: [{ title: 'Bond', childCount: 25, onHome: true }] } },
      'PUT /library/sections/1/collections/home': json({ error: 'Not allowed' }, 403),
    });
    const btn = () => w.findAll('button').find(b => b.text() === 'Remove from home' || b.text() === 'Show on home')!;
    expect(btn().text()).toBe('Remove from home');
    await btn().trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Not allowed');
    expect(btn().text()).toBe('Remove from home');
    expect(w.get('.crumbs').text()).toContain('Filme · Collections');
  });
});

describe('a library: big ones, the letters by finger, the more controls', () => {
  const paged = (total: number) => (c: Call) => { const start = Number(new URLSearchParams(c.path.split('?')[1]).get('start')); return page(Math.max(0, Math.min(60, total - start)), total, start); };
  const drawn = () => w!.findAll('.grid > [data-i]').map(e => Number(e.attributes('data-i')));
  const space = () => w!.findAll('.grid-space').map(e => e.attributes('style'));

  it('a big library draws only the cards near the screen and moves them along when scrolled', async () => {
    vi.stubGlobal('scrollTo', vi.fn());
    const w = await open({}, {
      'GET /library/sections/1/all': paged(5000),
      'GET /library/sections/1/firstCharacter': { MediaContainer: { Directory: [{ key: 'A', size: 4000 }, { key: 'Z', size: 1000 }] } },
    });
    await flushPromises();
    // (Here a row is one card, 60 px tall: the screen and 1500 px above and below.)
    expect(drawn()[0]).toBe(0);
    expect(drawn().length).toBeLessThan(100);
    expect(space()).toHaveLength(1);
    const grid = w.get('.grid').element as HTMLElement;
    grid.getBoundingClientRect = () => ({ top: -6000, bottom: 0, left: 0, right: 0, width: 0, height: 0, x: 0, y: -6000, toJSON() {} });
    window.dispatchEvent(new Event('scroll'));
    await new Promise(r => setTimeout(r, 50));
    await flushPromises();
    expect(drawn()[0]).toBeGreaterThan(50);
    expect(drawn()).toContain(100);
    expect(space()).toHaveLength(2);
    expect(space()[0]).toBe(`height: ${drawn()[0] * 60}px;`);
    // A letter far down: to its row's place, though its card is not drawn, and its page loaded.
    await w.findAll('.letters button')[1].trigger('click');
    await flushPromises();
    expect(scrollTo).toHaveBeenCalledWith({ top: -6000 + 4000 * 60 - 60 - 12, behavior: 'smooth' });
    expect(allAsked().at(-1)).toBe('sort=title:asc&start=3960&size=60');
  });

  it('a finger resting on the letters runs down them and the list follows; moving at once scrolls as usual', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    vi.stubGlobal('scrollTo', vi.fn());
    try {
      const w = await open({}, {
        'GET /library/sections/1/all': paged(100),
        'GET /library/sections/1/firstCharacter': { MediaContainer: { Directory: [{ key: 'A', size: 70 }, { key: 'Z', size: 30 }] } },
      });
      const box = w.get('.letters');
      w.findAll('.letters button').forEach((b, n) => { (b.element as HTMLElement).getBoundingClientRect = () => ({ top: 100 + n * 20, height: 20, bottom: 120 + n * 20, left: 0, right: 0, width: 0, x: 0, y: 0, toJSON() {} }); });
      const touch = (type: string, y: number) => box.element.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { touches: [{ clientY: y }] }));
      // Moved at once: the page scrolls, no letter.
      touch('touchstart', 110);
      touch('touchmove', 140);
      vi.advanceTimersByTime(300);
      await flushPromises();
      expect(w.find('.letterbubble').exists()).toBe(false);
      // Resting a moment: the bubble shows the letter under the finger, and running down jumps to the next.
      touch('touchstart', 110);
      vi.advanceTimersByTime(200);
      await flushPromises();
      expect(w.get('.letterbubble').text()).toBe('A');
      touch('touchmove', 130);
      await flushPromises();
      expect(w.get('.letterbubble').text()).toBe('Z');
      expect(allAsked().at(-1)).toBe('sort=title:asc&start=60&size=60');
      touch('touchend', 130);
      await flushPromises();
      expect(w.find('.letterbubble').exists()).toBe(false);
    } finally { vi.useRealTimers(); }
  });

  it('years and file type into the address, "More" folds them; something short; the home row switched; the dice failing', async () => {
    let w = await open({}, { 'GET /library/sections/1/all': (c: Call) => (c.path.includes('size=1&') || c.path.endsWith('size=1') ? json({ error: 'Gone' }, 500) : page(3, 3)) });
    const more = w.get('.toolsmore');
    expect(more.attributes('aria-expanded')).toBe('false');
    await more.trigger('click');
    expect(more.attributes('aria-expanded')).toBe('true');
    await w.get('input[aria-label="Year from"]').setValue('1990');
    await w.get('input[aria-label="Year from"]').trigger('change');
    await flushPromises();
    await w.get('input[aria-label="Year to"]').setValue(' 1999 ');
    await w.get('input[aria-label="Year to"]').trigger('change');
    await flushPromises();
    await w.get('select[aria-label="File type"]').setValue('mkv');
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ from: '1990', to: '1999', container: 'mkv' });
    expect(allAsked().at(-1)).toBe('year>=1990&year<=1999&container=mkv&sort=title:asc&start=0&size=60');
    await w.get('button[aria-label="Pick one at random"]').trigger('click');
    await flushPromises();
    expect(w.get('.err').text()).toBe('Gone');
    await w.get('button[aria-label="Something short"]').trigger('click');
    expect(w.findComponent({ name: 'ShortDialog' }).exists()).toBe(true);
    w.findComponent({ name: 'ShortDialog' }).vm.$emit('close');
    await flushPromises();
    expect(w.findComponent({ name: 'ShortDialog' }).exists()).toBe(false);
    w.unmount();
    w = await open({ collection: 'Bond' }, {
      'GET /library/sections/1/collections': { MediaContainer: { Metadata: [{ title: 'Bond', childCount: 25 }] } },
      'PUT /library/sections/1/collections/home': {},
    });
    await w.findAll('button').find(b => b.text() === 'Show on home')!.trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PUT')!.body).toEqual({ title: 'Bond', on: true });
    expect(w.findAll('button').some(b => b.text() === 'Remove from home')).toBe(true);
    expect(w.findAll('button').some(b => b.text() === 'Scan now')).toBe(false);
  });
});

describe('new titles in an open library', () => {
  const list = (ids: number[]) => ({ MediaContainer: { totalSize: ids.length, Metadata: ids.map(id => ({ id, type: 'movie', title: 'T' + id })) } });
  const shown = () => w!.findAll('.card').map(c => c.text());
  afterEach(() => { vi.useRealTimers(); Object.defineProperty(window, 'scrollY', { value: 0, configurable: true, writable: true }); });

  it('come in by themselves at the top; scrolled down or with something selected they wait', async () => {
    vi.useFakeTimers();
    let ids = [1, 2];
    await open({}, { 'GET /library/sections/1/all': () => list(ids) });
    expect(shown()).toEqual(['T1', 'T2']);
    ids = [1, 9, 2];
    activity.finished++;
    await vi.advanceTimersByTimeAsync(8100);
    expect(shown()).toEqual(['T1', 'T9', 'T2']);
    // Further down: nothing moves until back at the top.
    ids = [5, 1, 9, 2];
    Object.defineProperty(window, 'scrollY', { value: 900, configurable: true, writable: true });
    activity.finished++;
    await vi.advanceTimersByTimeAsync(20000);
    expect(shown()).toHaveLength(3);
    window.scrollY = 0;
    await vi.advanceTimersByTimeAsync(2100);
    expect(shown()).toEqual(['T5', 'T1', 'T9', 'T2']);
    // Something selected.
    ids = [1];
    w!.findAllComponents({ name: 'PosterCard' })[0].vm.$emit('pick', new MouseEvent('click'));
    activity.finished++;
    await vi.advanceTimersByTimeAsync(20000);
    expect(shown()).toHaveLength(4);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await vi.advanceTimersByTimeAsync(2100);
    expect(shown()).toEqual(['T1']);
  });

  it('in random order nothing is asked again', async () => {
    vi.useFakeTimers();
    localStorage.setItem('vue-lib:1', JSON.stringify({ sort: 'random:asc' }));
    await open();
    const n = allAsked().length;
    activity.finished++;
    await vi.advanceTimersByTimeAsync(30000);
    expect(allAsked()).toHaveLength(n);
  });
});
