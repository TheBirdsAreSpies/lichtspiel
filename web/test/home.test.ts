// Home (views/HomeView.vue): the banner, the server's rows with coming soon among them, customizing.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { activity } from '../src/activity';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import HomeView from '../src/views/HomeView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const global = {
  plugins: [router],
  stubs: {
    teleport: true, ShortDialog: { template: '<div class="short-dialog"></div>' },
    SpotBanner: { props: ['spots'], template: '<div class="spots"><i v-for="s in spots" :key="s.it.id">{{ s.it.title }}|{{ s.label }}</i></div>' },
    ComingRow: { props: ['entries'], template: '<section class="row coming">{{ entries.length }}</section>' },
    PosterRow: { props: ['title', 'items', 'cont'], emits: ['changed'], template: '<section class="row poster-row" :data-cont="cont"><h2>{{ title }}</h2><slot name="head" /><b v-for="i in items" :key="i.id">{{ i.title }}</b></section>' },
  },
};
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const rowTitles = (w: VueWrapper) => w.findAll('section.row').map(r => (r.classes('coming') ? 'Coming Soon' : r.get('h2').text()));
const spots = (w: VueWrapper) => w.findAll('.spots i').map(i => i.text());

const m = (id: number, title: string, x: Record<string, unknown> = {}) => ({ id, ratingKey: String(id), type: 'movie', title, ...x });
const HUBS = { MediaContainer: { Hub: [
  { hubIdentifier: 'continueWatching', title: 'Continue Watching', Metadata: [m(1, 'Heat', { viewOffset: 1000 }), m(2, 'Pilot', { type: 'episode', grandparentRatingKey: '30' }), m(3, 'Two', { type: 'episode', grandparentRatingKey: '31' })] },
  { hubIdentifier: 'watchlist', title: 'Watchlist', Metadata: [m(4, 'Alien')] },
  { hubIdentifier: 'recentlyAddedMovies', title: 'Recently Added Movies', Metadata: [m(5, 'Up'), m(6, 'Seen', { viewCount: 1 }), m(7, 'Gone', { missing: true })] },
  { hubIdentifier: 'recentlyAddedEpisodes', title: 'Recently Added Episodes', Metadata: [m(8, 'Ep A', { type: 'episode', grandparentRatingKey: '30' }), m(9, 'Ep B', { type: 'episode', grandparentRatingKey: '32' })] },
] } };
let me = 1;
async function open(layout: Record<string, unknown> | null = null, more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /hubs': HUBS, 'GET /api/upcoming': { today: '2026-12-06', entries: [{ kind: 'episode', title: 'Lost', date: '2026-12-07' }] },
    'POST /api/me/prefs': {}, ...more });
  // Each test as another person: the rows of the last visit are kept per person.
  session.me = { id: me++, username: 'anna', admin: false, prefs: layout ? { homeLayout: JSON.stringify(layout) } : {} } as never;
  const w = mount(HomeView, { global });
  await flushPromises();
  return w;
}

beforeEach(() => {
  setLang('en');
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => vi.unstubAllGlobals());

describe('home', () => {
  it("the server's rows, coming soon after continue watching and the watchlist", async () => {
    const w = await open();
    expect(rowTitles(w)).toEqual(['Continue Watching', 'Watchlist', 'Coming Soon', 'Recently Added Movies', 'Recently Added Episodes']);
    expect(w.get('[data-cont=true] h2').text()).toBe('Continue Watching');
    // "Something short" on the first row it picks from.
    expect(w.findAll('section.row')[0].text()).toContain('⏱ Something short');
    await button(w, '⏱ Something short').trigger('click');
    expect(w.find('.short-dialog').exists()).toBe(true);
  });

  it('titles are selected in the rows: a title in two rows in both, Shift within a row, all of a row, watched for all', async () => {
    const twice = { MediaContainer: { Hub: [HUBS.MediaContainer.Hub[0], { hubIdentifier: 'watchlist', title: 'Watchlist', Metadata: [m(4, 'Alien'), m(1, 'Heat')] }] } };
    calls = fakeServer({ 'GET /hubs': twice, 'GET /api/upcoming': { entries: [] }, 'GET /playlists': { MediaContainer: {} }, 'POST /:/scrobble': {} });
    session.me = { id: me++, username: 'anna', admin: false, prefs: {} } as never;
    const w = mount(HomeView, { global: { plugins: [router], stubs: { teleport: true, SpotBanner: true, ComingRow: true, ShortDialog: true } } });
    await flushPromises();
    const marked = () => w.findAll('.card.picked .t').map(x => x.text());
    const circles = () => w.findAll('.card .pick');
    await circles()[0].trigger('click');
    expect(marked()).toEqual(['Heat', 'Heat']);
    expect(w.get('.pickbar').text()).toContain('1 selected');
    await circles()[1].trigger('click', { shiftKey: true });
    expect(w.get('.pickbar').text()).toContain('2 selected');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(w.find('.pickbar').exists()).toBe(false);
    await circles()[0].trigger('click');
    await button(w, 'Mark watched').trigger('click');
    await flushPromises();
    expect(calls.filter(c => c.method === 'POST').map(c => c.path)).toEqual(['/:/scrobble?key=1']);
    expect(w.find('.pickbar').exists()).toBe(false);
    w.unmount();
  });

  it('the banner: where you left off, then what is new and not seen; one per show, at most five', async () => {
    const w = await open();
    expect(spots(w)).toEqual(['Heat|Continue Watching', 'Pilot|Continue Watching', 'Up|Recently Added Movies', 'Ep B|Recently Added Episodes']);
  });

  it('the banner from the watchlist only, or switched off', async () => {
    let w = await open({ bannerFrom: 'watchlist' });
    expect(spots(w)).toEqual(['Alien|Watchlist']);
    w = await open({ banner: false });
    expect(w.find('.spots').exists()).toBe(false);
    expect(w.get('h1').text()).toBe('Home');
  });

  it('a banner choice with nothing to show falls back to the default', async () => {
    const w = await open({ bannerFrom: 'new' }, { 'GET /hubs': { MediaContainer: { Hub: [HUBS.MediaContainer.Hub[0]] } } });
    expect(spots(w)).toEqual(['Heat|Continue Watching', 'Pilot|Continue Watching']);
  });

  it('at random: in turn from each library, not seen yet', async () => {
    const w = await open({ bannerFrom: 'random' }, {
      'GET /library/sections/1/all': { MediaContainer: { Metadata: [m(41, 'M1'), m(42, 'M2')] } },
      'GET /library/sections/2/all': { MediaContainer: { Metadata: [{ id: 51, type: 'show', title: 'S1' }] } },
    });
    expect(spots(w)).toEqual(['M1|Filme', 'S1|Serien', 'M2|Filme']);
    expect(calls.find(c => c.path.startsWith('/library/sections/2'))?.path).toContain('unwatched_leaves=1');
    expect(calls.find(c => c.path.startsWith('/library/sections/1'))?.path).toContain('unwatched=1');
  });

  it('customized: rows in the order chosen, hidden ones left out, new ones at the end; saved with the account', async () => {
    let w = await open({ order: ['recentlyAddedMovies', 'upcoming', 'continueWatching'], hidden: ['watchlist'] });
    expect(rowTitles(w)).toEqual(['Recently Added Movies', 'Coming Soon', 'Continue Watching', 'Recently Added Episodes']);
    // "Something short" moves along to the first row it picks from.
    expect(w.findAll('section.row')[2].text()).toContain('⏱ Something short');
    w = await open();
    await button(w, 'Customize home').trigger('click');
    const lis = () => w.findAll('.home-rows .li');
    expect(lis().map(l => l.text().split('▲')[0].trim())).toEqual(['Continue Watching', 'Watchlist', 'Coming Soon', 'Recently Added Movies', 'Recently Added Episodes']);
    expect(lis()[0].findAll('button')[0].attributes('disabled')).toBeDefined();
    await lis()[1].findAll('button')[0].trigger('click');  // the watchlist up
    await lis()[4].get('input').setValue(false);          // episodes hidden
    await w.get('#home-banner-from').setValue('new');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(JSON.parse((calls.find(c => c.method === 'POST')!.body as Record<string, string>).homeLayout)).toEqual({
      order: ['watchlist', 'continueWatching', 'upcoming', 'recentlyAddedMovies', 'recentlyAddedEpisodes'], hidden: ['recentlyAddedEpisodes'], banner: true, bannerFrom: 'new',
    });
    expect(rowTitles(w)).toEqual(['Watchlist', 'Continue Watching', 'Coming Soon', 'Recently Added Movies']);
    await button(w, 'Customize home').trigger('click');
    await button(w, 'Reset').trigger('click');
    await flushPromises();
    expect(calls.filter(c => c.method === 'POST').at(-1)?.body).toEqual({ homeLayout: '{}' });
    expect(rowTitles(w)).toHaveLength(5);
  });

  it('all rows hidden says so; a broken layout counts as none', async () => {
    let w = await open({ hidden: ['continueWatching', 'watchlist', 'upcoming', 'recentlyAddedMovies', 'recentlyAddedEpisodes'] });
    expect(w.text()).toContain('All rows are hidden.');
    session.me = { id: me++, username: 'x', admin: false, prefs: { homeLayout: '{nope' } } as never;
    w = mount(HomeView, { global });
    await flushPromises();
    expect(rowTitles(w)).toHaveLength(5);
  });

  it('no libraries: for the owner the way to add one, for others why', async () => {
    session.sections = [];
    let w = await open(null, { 'GET /hubs': { MediaContainer: { Hub: [] } } });
    expect(w.text()).toContain('The owner has not shared any libraries with you yet.');
    session.me = { id: me++, username: 'o', admin: true, prefs: {} } as never;
    w = mount(HomeView, { global });
    await flushPromises();
    expect(w.get('a.btn').attributes('href')).toContain('/libraries');
  });

  it('libraries still empty; the server down', async () => {
    let w = await open(null, { 'GET /hubs': { MediaContainer: { Hub: [] } }, 'GET /api/upcoming': { entries: [] } });
    expect(w.text()).toContain('Nothing here yet.');
    w = await open(null, { 'GET /hubs': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
  });

  it('new titles come in by themselves: something finished, now and then, the tab seen again; not under a dialog', async () => {
    vi.useFakeTimers();
    let w: VueWrapper | undefined;
    try {
      let hubs: unknown = HUBS;
      w = await open(null, { 'GET /hubs': () => hubs });
      const asked = () => calls.filter(c => c.path === '/hubs').length;
      hubs = { MediaContainer: { Hub: [{ hubIdentifier: 'recentlyAddedMovies', title: 'Recently Added Movies', Metadata: [m(70, 'Brand new')] }] } };
      activity.finished++; await flushPromises();
      activity.finished++; await flushPromises();
      expect(asked()).toBe(1);  // not more often than every 8 seconds
      await vi.advanceTimersByTimeAsync(8000);
      expect(asked()).toBe(2);
      expect(w.text()).toContain('Brand new');
      await vi.advanceTimersByTimeAsync(3 * 60000);
      expect(asked()).toBe(3);
      await vi.advanceTimersByTimeAsync(10000);
      document.dispatchEvent(new Event('visibilitychange'));
      await vi.advanceTimersByTimeAsync(0);
      expect(asked()).toBe(4);
      const dialog = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'modal' }));
      activity.finished++; await flushPromises();
      await vi.advanceTimersByTimeAsync(20000);
      expect(asked()).toBe(4);
      dialog.remove();
      await vi.advanceTimersByTimeAsync(8000);
      expect(asked()).toBe(5);
      w.unmount(); w = undefined;
      await vi.advanceTimersByTimeAsync(10 * 60000);
      expect(asked()).toBe(5);
    } finally { w?.unmount(); vi.useRealTimers(); }
  });

  it('coming back shows the last rows at once, the fresh ones when they come; not for someone else', async () => {
    let w = await open();
    const id = (session.me as { id: number }).id;
    w.unmount();
    let answer!: (v: unknown) => void;
    calls = fakeServer({ 'GET /hubs': () => new Promise(r => { answer = r; }), 'GET /api/upcoming': { entries: [] } });
    w = mount(HomeView, { global });
    expect(rowTitles(w)).toContain('Continue Watching');
    answer({ MediaContainer: { Hub: [{ hubIdentifier: 'watchlist', title: 'Watchlist', Metadata: [m(4, 'Alien')] }] } });
    await flushPromises();
    expect(rowTitles(w)).toEqual(['Watchlist']);
    w.unmount();
    session.me = { id: id + 1000, username: 'ben', admin: false, prefs: {} } as never;
    calls = fakeServer({ 'GET /hubs': () => new Promise(() => {}), 'GET /api/upcoming': { entries: [] } });
    w = mount(HomeView, { global });
    expect(w.find('.skel').exists()).toBe(true);
  });
});
