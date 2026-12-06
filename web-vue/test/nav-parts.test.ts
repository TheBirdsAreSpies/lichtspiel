// Parts of pages: the libraries in the left menu (SideList), an episode's steps (EpisodeNav), the dice's pick
// (RandomPick), the "Coming Soon" row (ComingRow).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { navList } from '../src/nav';
import { panels } from '../src/plugins';
import { router } from '../src/router';
import ComingRow from '../src/components/ComingRow.vue';
import EpisodeNav from '../src/components/EpisodeNav.vue';
import RandomPick from '../src/components/RandomPick.vue';
import SideList from '../src/components/SideList.vue';
import { fakeServer, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { plugins: [router], stubs: { teleport: true, Icon: true, SectionMenu: true, PosterCard: { props: ['item'], template: '<a class="pc" href="#">{{ item.title }}</a>' } } };
const md = (items: unknown[]) => ({ MediaContainer: { Metadata: items } });
function mountIt(c: object, props: Record<string, unknown>, routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'PUT /api/me/sidebar': {}, 'POST /api/me/prefs': {}, ...routes });
  w = mount(c as never, { props: props as never, global, attachTo: document.body });
  return w;
}
const keys = () => navList.value.map(e => (e.hidden ? '-' : '') + e.key);

beforeEach(async () => {
  setLang('en');
  panels.list = [];
  session.me = { id: 1, username: 'anna', admin: true, prefs: {}, sidebar: { order: [], hidden: ['stats'] } } as never;
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie', videoCount: 812, count: 800 }, { id: 2, key: '2', title: 'Serien', type: 'show', count: 95 }] as never;
  await router.push('/');
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('the libraries in the menu', () => {
  it('the pinned ones with their counts; the rest under "More", open while one of them is shown', async () => {
    const w = mountIt(SideList, {});
    expect(w.findAll('.nav-item .nav span').map(s => s.text())).toEqual(['Filme', 'Serien', 'Playlists']);
    expect(w.findAll('.nav-num').map(n => n.text()).slice(0, 2)).toEqual(['812', '95']);
    expect(w.findAll('.nav-num')[1].attributes('title')).toBe('95 shows');
    expect(w.get('.morehead').text()).toContain('▸ 1');
    await router.push('/stats');
    await flushPromises();
    expect(w.get('.morehead').text()).toContain('▾ 1');
    expect(w.findAll('.nav.on').map(a => a.text())).toEqual(['Statistics']);
  });

  it('"More" opened by hand is kept with the account', async () => {
    const w = mountIt(SideList, {});
    await w.get('.morehead').trigger('click');
    expect(calls.find(c => c.path === '/api/me/prefs')?.body).toEqual({ navMore: '1' });
    expect(w.findAll('.nav-item')).toHaveLength(4);
  });

  it('editing: arrows within its group (none past the ends), ✕ and +; pin all; the standard order', async () => {
    const w = mountIt(SideList, {});
    await w.get('.navhead-more').trigger('click');
    await w.findAll('.menu-row').find(b => b.text() === 'Edit the menu')!.trigger('click');
    const row = (key: string) => w.findAll('.edit-row').find(r => r.get('.n').text() === key)!;
    expect(row('Filme').get('[aria-label="Move up"]').attributes('disabled')).toBeDefined();
    expect(row('Playlists').get('[aria-label="Move down"]').attributes('disabled')).toBeDefined();
    expect(row('Statistics').get('[aria-label="Move up"]').attributes('disabled')).toBeDefined();
    await row('Filme').get('[aria-label="Move down"]').trigger('click');
    expect(keys()).toEqual(['s2', 's1', 'playlists', '-stats']);
    expect(calls.at(-1)?.body).toEqual({ order: ['s2', 's1', 'playlists', 'stats'], hidden: ['stats'] });
    await row('Statistics').get('[aria-label="Pin"]').trigger('click');
    expect(keys()).toEqual(['s2', 's1', 'playlists', 'stats']);
    await row('Serien').get('[aria-label="Unpin"]').trigger('click');
    expect(keys()).toEqual(['s1', 'playlists', 'stats', '-s2']);
    await w.findAll('button').find(b => b.text() === 'Done')!.trigger('click');
    await w.get('.navhead-more').trigger('click');
    await w.findAll('.menu-row').find(b => b.text() === 'Pin all')!.trigger('click');
    expect(keys()).toEqual(['s1', 'playlists', 'stats', 's2']);
    await w.get('.navhead-more').trigger('click');
    await w.findAll('.menu-row').find(b => b.text() === 'Back to the standard order')!.trigger('click');
    expect(keys()).toEqual(['s1', 's2', 'playlists', 'stats']);
  });

  it('a dragged row dropped among the others is unpinned there', async () => {
    const w = mountIt(SideList, {});
    await w.get('.navhead-more').trigger('click');
    await w.findAll('.menu-row').find(b => b.text() === 'Edit the menu')!.trigger('click');
    const rows = w.findAll('.edit-row');
    await rows[0].trigger('dragstart');
    vi.spyOn(rows[3].element, 'getBoundingClientRect').mockReturnValue({ top: 0, height: 20 } as DOMRect);
    await rows[3].trigger('drop', { clientY: 15 });
    expect(keys()).toEqual(['s2', 'playlists', '-stats', '-s1']);
  });
});

describe("an episode's steps", () => {
  const EP = { id: 42, type: 'episode', title: 'Two', index: 2, parentIndex: 1, grandparentRatingKey: '30', parentRatingKey: '40' } as Item;
  const ALL = md([
    { id: 41, type: 'episode', title: 'One', index: 1, parentIndex: 1 }, EP, { id: 51, type: 'episode', title: 'Next season', index: 1, parentIndex: 2 },
  ]);

  it('the one before and after, across seasons; the season to pick from with this one ticked', async () => {
    const w = mountIt(EpisodeNav, { it: EP }, { 'GET /library/metadata/30/allLeaves': ALL, 'GET /library/metadata/40/children': md([{ id: 41, title: 'One', index: 1 }, { id: 42, title: 'Two', index: 2 }]) });
    await flushPromises();
    const [prev, , next] = w.findAll('.ep-btn');
    expect(prev.attributes('title')).toBe('Previous episode: S1 · E1 · One');
    expect(next.attributes('title')).toBe('Next episode: S2 · E1 · Next season');
    await w.get('.ep-list').trigger('click');
    await flushPromises();
    expect(w.findAll('.ep-menu .menu-row').map(r => [r.text(), r.attributes('aria-checked')])).toEqual([['E1 — One', 'false'], ['E2 — Two', 'true']]);
    await w.findAll('.ep-menu .menu-row')[0].trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/41'));
    expect(w.find('.ep-menu').exists()).toBe(false);
    await next.trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/51'));
  });

  it('the first of all has nothing before; Escape closes the list', async () => {
    const w = mountIt(EpisodeNav, { it: { ...EP, id: 41, index: 1 } }, { 'GET /library/metadata/30/allLeaves': ALL, 'GET /library/metadata/40/children': md([{ id: 41, title: 'One', index: 1 }]) });
    await flushPromises();
    expect(w.findAll('.ep-btn')[0].attributes('disabled')).toBeDefined();
    expect(w.findAll('.ep-btn')[2].attributes('disabled')).toBeUndefined();
    await w.get('.ep-list').trigger('click');
    await flushPromises();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(w.find('.ep-menu').exists()).toBe(false);
  });
});

describe("the dice's pick", () => {
  it('a show: how many episodes, three genres; its next episode played', async () => {
    const w = mountIt(RandomPick, { item: { id: 30, type: 'show', title: 'Lost', year: 2004, leafCount: 121, genres: ['Drama', 'Mystery', 'Sci-Fi', 'Action'] } }, {
      'GET /library/metadata/30/allLeaves': md([{ id: 31, viewCount: 1 }, { id: 32 }]),
    });
    expect(w.text()).toContain('2004 · 121 episodes · Drama · Mystery · Sci-Fi');
    await w.findAll('button').find(b => b.text() === '▶ Play next episode')!.trigger('click');
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('32'));
    expect(w.emitted('close')).toHaveLength(1);
  });

  it('another one asked for; more info opens its page', async () => {
    const w = mountIt(RandomPick, { item: { id: 7, type: 'movie', title: 'Heat', duration: 10_200_000, Media: [{}] } });
    await w.findAll('button').find(b => b.text() === '🎲 Another one')!.trigger('click');
    expect(w.emitted('again')).toHaveLength(1);
    await w.findAll('button').find(b => b.text() === 'More info')!.trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/7'));
  });
});

describe('the "Coming Soon" row', () => {
  it("one card a show with how many more follow; every movie; none: no row", () => {
    const e = (x: Record<string, unknown>) => ({ date: '2026-12-24', ...x });
    let w = mountIt(ComingRow, { entries: [
      e({ kind: 'episode', show_id: 30, title: 'Lost', season: 7, episode: 1, name: 'Back' }), e({ kind: 'episode', show_id: 30, title: 'Lost', season: 7, episode: 2 }),
      e({ kind: 'episode', show_id: 30, title: 'Lost', season: 7, episode: 3 }), e({ kind: 'movie', title: 'Dune 3', year: 2026 }), e({ kind: 'movie', title: 'Dune 3', year: 2026 }),
    ] });
    expect(w.findAll('.card .s').map(s => s.text())).toEqual(['Lost · S7 E1 · Back', 'Dune 3 · 2026', 'Dune 3 · 2026']);
    expect(w.get('.badge').text()).toBe('+2');
    expect(w.findAll('.card')[0].attributes('href')).toContain('/item/30');
    w.unmount();
    w = mountIt(ComingRow, { entries: [] });
    expect(w.find('section').exists()).toBe(false);
  });
});
