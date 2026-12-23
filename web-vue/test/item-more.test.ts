// A title's page (views/ItemView.vue) beyond item.test.ts: a show's season tabs (the season's poster, its page,
// the show's poster back, the menu by a second click, a right click or a held finger), one season alone, a
// season's own page, the colours of the picture when it is off, a logo that fails, a page read again after a
// change, the next episode from the shown ones when the show's list fails, extras of each kind.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import ItemView from '../src/views/ItemView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

vi.mock('../src/tint', () => ({ pictureTint: vi.fn(async (src: string) => (src.includes('/art') ? 'rgb(1, 2, 3)' : 'rgb(4, 5, 6)')) }));

let w: VueWrapper | null = null;
let calls: Call[] = [];
const opened: { el: unknown, toggle: boolean }[] = [];
const global = {
  plugins: [router],
  stubs: {
    teleport: true, EditDetails: true, ScoreBadges: true, ActivityRow: true, MediaPanel: true, StarRating: true, Icon: true, PickBar: true, EpisodeNav: true, TrackPicker: true,
    ItemMenu: { props: ['item'], emits: ['changed', 'removed', 'select'], template: '<span class="menu" @click="$emit(\'changed\')">{{ item && item.title }}</span>', methods: { openAt(el: unknown, toggle = false) { opened.push({ el, toggle }); } } },
    PosterRow: { props: ['title', 'items'], template: '<section class="prow">{{ title }}<slot /></section>' },
  },
};
const md = (...items: Record<string, unknown>[]) => ({ MediaContainer: { Metadata: items } });
const ep = (id: number, index: number, x: Record<string, unknown> = {}) => ({ id, ratingKey: String(id), type: 'episode', title: 'E' + id, index, parentIndex: 1, grandparentRatingKey: '30', ...x });
async function open(id: string, routes: Record<string, Answer>) {
  calls = fakeServer({ 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...routes });
  await router.push('/item/' + id);
  w = mount(ItemView, { props: { id }, global, attachTo: document.body });
  await flushPromises();
  await flushPromises();
  return w;
}
const tabs = (w: VueWrapper) => w.findAll('.stabs:not(.parts) button');
const SHOW = {
  'GET /library/metadata/30': md({ id: 30, ratingKey: '30', type: 'show', title: 'Lost', thumb: '/t/30' }),
  'GET /library/metadata/30/children': md(
    { id: 41, type: 'season', title: 'Season 1', index: 1, leafCount: 3, viewedLeafCount: 1, thumb: '/t/41' },
    { id: 42, type: 'season', title: 'Season 2', index: 2, leafCount: 2, viewedLeafCount: 0 },
  ),
  'GET /library/metadata/41/children': md(ep(410, 1, { viewCount: 1 }), ep(411, 2, { viewOffset: 60_000, duration: 600_000 }), ep(412, 3, { missing: true })),
  'GET /library/metadata/42/children': md(ep(420, 1)),
  'GET /library/metadata/30/related': { MediaContainer: { Hub: [] } },
};

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  opened.length = 0;
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
});
afterEach(() => { w?.unmount(); w = null; vi.useRealTimers(); document.body.innerHTML = ''; });

describe("a title's page, the rest", () => {
  it('the season tabs: how many are seen, the season\'s poster, its page, the show\'s poster back, the menu on a second click by keyboard', async () => {
    const w = await open('30', SHOW);
    expect(tabs(w).map(b => b.text())).toEqual(['Season 11/3⋯', 'Season 22']);
    // Up next under the poster: the one begun.
    expect(w.get('.poster-cap').text()).toBe('Current — S1 · E2');
    expect(w.get('.poster-cap').attributes('href')).toContain('/item/411');
    // The episodes of the season: where one stopped, one gone.
    expect(w.findAll('.ep-card .s').map(s => s.text())).toEqual(['Episode 1', 'Episode 2 · 10 min · stopped at 1:00', 'Unavailable · Episode 3']);
    await tabs(w)[0].trigger('click');
    expect(w.get('.poster-col img').attributes('src')).toContain('/t/41');
    expect(w.get('.poster').attributes('title')).toBe('Open season');
    // The chosen tab again: its menu, for the season.
    await tabs(w)[0].trigger('click');
    expect(opened).toHaveLength(1);
    expect(opened[0].toggle).toBe(true);
    expect(w.findAll('.menu').map(m => m.text())).toContain('Season 1');
    // The show's poster back; then the season's poster again opens the season's page.
    await w.get('.poster-back').trigger('click');
    expect(w.get('.poster-col img').attributes('src')).toContain('/t/30');
    await tabs(w)[1].trigger('click');
    await flushPromises();
    await w.get('.poster').trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/item/42');
  });

  it('a season\'s menu at its "⋯" at once, not by a click on the rest of the tab', async () => {
    const w = await open('30', SHOW);
    const src = () => w.get('.poster-col img').attributes('src');
    for (let i = 0; i < 3; i++) await tabs(w)[0].trigger('click', { detail: 1 });
    expect(opened).toHaveLength(0);
    expect(src()).toContain('/t/41');
    await w.get('.poster-back').trigger('click');
    await w.get('.stabs .more').trigger('click', { detail: 1 });
    expect(opened).toHaveLength(1);
    expect(src()).toContain('/t/30');
  });

  it('a season\'s menu by a right click, or a finger held on its tab (not when it moves away)', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const w = await open('30', SHOW);
    await tabs(w)[1].trigger('contextmenu');
    expect(opened).toHaveLength(1);
    await tabs(w)[1].trigger('pointerdown', { pointerType: 'touch', clientX: 10, clientY: 10 });
    await tabs(w)[1].trigger('pointermove', { clientX: 40, clientY: 10 });
    vi.advanceTimersByTime(600);
    expect(opened).toHaveLength(1);
    await tabs(w)[1].trigger('pointerdown', { pointerType: 'touch', clientX: 10, clientY: 10 });
    vi.advanceTimersByTime(600);
    expect(opened).toHaveLength(2);
    // The finger lets go: the click that follows leaves the menu open and the season as it was.
    const before = tabs(w).map(b => b.classes('on'));
    await tabs(w)[1].trigger('click');
    expect(tabs(w).map(b => b.classes('on'))).toEqual(before);
    // A mouse does not hold.
    await tabs(w)[0].trigger('pointerdown', { pointerType: 'mouse' });
    vi.advanceTimersByTime(600);
    expect(opened).toHaveLength(2);
  });

  it('one season alone: no tabs, the heading names it; a season\'s own page lists its episodes', async () => {
    let w = await open('30', { ...SHOW, 'GET /library/metadata/30/children': md({ id: 41, type: 'season', title: 'Season 1', index: 1, leafCount: 3 }) });
    expect(tabs(w)).toHaveLength(0);
    expect(w.get('h2').text()).toBe('Episodes · Season 1');
    w.unmount();
    w = await open('41', {
      'GET /library/metadata/41': md({ id: 41, ratingKey: '41', type: 'season', title: 'Season 1', parentTitle: 'Lost', parentRatingKey: '30', index: 1, leafCount: 3, viewedLeafCount: 1 }),
      'GET /library/metadata/41/children': SHOW['GET /library/metadata/41/children'],
      'GET /library/metadata/30': SHOW['GET /library/metadata/30'],
    });
    expect(w.get('h1').text()).toBe('Season 1');
    expect(w.get('h2').text()).toBe('Episodes');
    expect(w.get('.crumbs a').text()).toBe('Lost');
    expect(w.text()).toContain('1/3 watched');
    expect(w.findAll('.ep-card')).toHaveLength(3);
  });

  it('the next episode from the ones shown when the show\'s list cannot be had', async () => {
    const w = await open('30', { ...SHOW, 'GET /library/metadata/30': md({ id: 30, ratingKey: '30', type: 'show', title: 'Lost', leafCount: 5, viewedLeafCount: 1 }),
      'GET /library/metadata/30/allLeaves': json({ error: 'busy' }, 503) });
    // (Season 1 shown, its second episode begun.)
    if (!tabs(w)[0].classes('on')) { await tabs(w)[0].trigger('click'); await flushPromises(); }
    const show = w.findAll('button').find(b => b.text() === '▶ Play next episode')!;
    await show.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe('/play/411?t=60');
  });

  it('with the picture off: the page in its colours, from the poster when the picture fails', async () => {
    localStorage.setItem('artBg', '0');
    const w = await open('7', { 'GET /library/metadata/7': md({ id: 7, ratingKey: '7', type: 'movie', title: 'Heat', thumb: '/t/7' }), 'GET /library/metadata/7/related': { MediaContainer: { Hub: [] } } });
    expect(w.get('.page-tint').attributes('style')).toContain('rgb(1, 2, 3)');
    expect(w.get('.hero').isVisible()).toBe(false);
    await w.get('.hero').trigger('error');
    await flushPromises();
    expect(w.get('.page-tint').attributes('style')).toContain('rgb(4, 5, 6)');
    expect(w.find('.hero').exists()).toBe(false);
  });

  it('a logo instead of the name, which comes when it does not load; a picture that loads fades in', async () => {
    const w = await open('7', { 'GET /library/metadata/7': md({ id: 7, ratingKey: '7', type: 'movie', title: 'Heat', clearLogo: '/logo/7' }), 'GET /library/metadata/7/related': { MediaContainer: { Hub: [] } } });
    expect(w.get('.title-logo').attributes('src')).toContain('/logo/7');
    expect(w.get('.title-logo').attributes('alt')).toBe('Heat');
    expect(w.get('h1').text()).toBe('');
    await w.get('.title-logo').trigger('error');
    expect(w.find('.title-logo').exists()).toBe(false);
    expect(w.get('h1').text()).toBe('Heat');
    await w.get('.hero').trigger('load');
    expect(w.get('.hero').classes()).toContain('in');
  });

  it('extras of each kind, online videos by their kind, the box names the site', async () => {
    const w = await open('7', {
      'GET /library/metadata/7': md({ id: 7, ratingKey: '7', type: 'movie', title: 'Heat', extra: { metadata_source: 'tmdb', trailers: [{ key: 'a1', type: 'Teaser', site: 'Vimeo' }, { key: 'b2', name: 'Szene', type: 'Clip' }, { key: '' }, { key: 'c3', type: 'Unknown' }] },
        Extras: [{ id: 70, type: 'clip', title: 'Making of', extraType: 'behindthescenes', duration: 120_000 }, { id: 71, type: 'clip', title: 'Gelöscht', extraType: 'deleted' }, { id: 72, type: 'clip', title: 'X' }] }),
      'GET /library/metadata/7/related': { MediaContainer: { Hub: [{ hubIdentifier: 'more', title: 'More by the director', Metadata: [{ id: 8, title: 'Ronin', type: 'movie' }] }] } },
    });
    const cards = w.findAll('.prow .extra').map(c => c.get('.s').text());
    expect(cards).toEqual(['Behind the scenes · 2 min', 'Deleted scene', 'Extra', 'Teaser · online', 'Scene · online', 'Extra · online']);
    expect(w.findAll('.prow').map(p => p.text())).toContain('More by the director');
    // No trailer file: the first online one is the trailer button, in a box.
    await w.findAll('button').find(b => b.text() === '▶ Trailer')!.trigger('click');
    expect(w.get('.yt iframe').attributes('src')).toContain('/embed/a1');
    expect(w.text()).toContain('Online video from Vimeo');
    // An extra plays as itself.
    await w.findAll('.prow .extra .poster')[0].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe('/play/70?t=0');
  });

  it('a change from the menu reads the page again, the season kept', async () => {
    const w = await open('30', SHOW);
    await tabs(w)[0].trigger('click');
    await flushPromises();
    const before = calls.filter(c => c.path === '/library/metadata/30').length;
    await w.findAll('.menu').find(m => m.text() === 'Season 1')!.trigger('click');
    await flushPromises();
    await flushPromises();
    expect(calls.filter(c => c.path === '/library/metadata/30').length).toBe(before + 1);
    expect(tabs(w)[0].classes()).toContain('on');
  });

  it('a page without anything in it: not found', async () => {
    const w = await open('9', { 'GET /library/metadata/9': md() });
    expect(w.get('.err').text()).toBe('Not found');
  });
});
