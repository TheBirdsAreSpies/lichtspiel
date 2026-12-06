// A title's page (views/ItemView.vue): the heading, a show's season chosen and remembered, its episodes, a long
// season in parts, not found.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import ItemView from '../src/views/ItemView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: {
    teleport: true, EditDetails: true, ScoreBadges: true, ActivityRow: true, MediaPanel: true, StarRating: true, Icon: true, PickBar: true, EpisodeNav: true, TrackPicker: true,
    ItemMenu: { template: '<span class="menu"></span>', methods: { openAt() {} } },
    PosterRow: { props: ['title', 'items'], template: '<section class="prow">{{ title }}</section>' },
  },
};
const md = (...items: Record<string, unknown>[]) => ({ MediaContainer: { Metadata: items } });
const ep = (id: number, index: number | null, x: Record<string, unknown> = {}) => ({ id, ratingKey: String(id), type: 'episode', title: 'E' + id, index, parentIndex: 1, grandparentRatingKey: '30', ...x });
async function open(id: string, routes: Record<string, Answer>) {
  calls = fakeServer({ 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...routes });
  await router.push('/item/' + id);
  w = mount(ItemView, { props: { id }, global });
  await flushPromises();
  await flushPromises();
  return w;
}
const seasons = (w: VueWrapper) => w.findAll('.stabs:not(.parts) button').map(b => [b.text(), b.classes('on')]);
const shownEps = (w: VueWrapper) => w.findAll('.ep-card .t').map(a => a.text());

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
  session.sections = [{ id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe("a title's page", () => {
  it('an episode is headed with its number, one without a number with its title alone', async () => {
    let w = await open('32', { 'GET /library/metadata/32': md(ep(32, 1, { title: 'Pilot' })), 'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'Lost' }) });
    expect(w.get('h1').text()).toBe('1. Pilot');
    w.unmount();
    w = await open('33', { 'GET /library/metadata/33': md(ep(33, null, { title: 'Behind the scenes' })), 'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'Lost' }) });
    expect(w.get('h1').text()).toBe('Behind the scenes');
  });

  it("a show opens on the first season with something left (not the specials), and remembers the one chosen", async () => {
    const routes = {
      'GET /library/metadata/30': md({ id: 30, ratingKey: '30', type: 'show', title: 'Lost' }),
      'GET /library/metadata/30/children': md(
        { id: 40, type: 'season', title: 'Specials', index: 0, leafCount: 2, viewedLeafCount: 0 },
        { id: 41, type: 'season', title: 'Season 1', index: 1, leafCount: 2, viewedLeafCount: 2 },
        { id: 42, type: 'season', title: 'Season 2', index: 2, leafCount: 2, viewedLeafCount: 0 },
      ),
      'GET /library/metadata/40/children': md(ep(400, 1)),
      'GET /library/metadata/41/children': md(ep(410, 1), ep(411, 2)),
      'GET /library/metadata/42/children': md(ep(420, 1), ep(421, 2), ep(422, 3)),
      'GET /library/metadata/30/related': { MediaContainer: { Hub: [] } },
    };
    let w = await open('30', routes);
    expect(seasons(w).find(s => s[1])?.[0]).toContain('Season 2');
    expect(shownEps(w)).toEqual(['E420', 'E421', 'E422']);
    await w.findAll('.stabs:not(.parts) button')[1].trigger('click');
    await flushPromises();
    expect(shownEps(w)).toEqual(['E410', 'E411']);
    w.unmount();
    // Back on the show: the season chosen.
    w = await open('30', routes);
    expect(seasons(w).find(s => s[1])?.[0]).toContain('Season 1');
  });

  it('a long season in parts (when asked for), opening on the part with the next episode', async () => {
    session.me = { id: 1, username: 'anna', admin: false, prefs: { splitSeasons: '1' } } as never;
    const eps = Array.from({ length: 58 }, (_, i) => ep(1000 + i, i + 1, { viewCount: i < 30 ? 1 : 0 }));
    const w = await open('50', {
      'GET /library/metadata/50': md({ id: 50, ratingKey: '50', type: 'season', title: 'Season 1', index: 1, parentRatingKey: '30' }),
      'GET /library/metadata/50/children': md(...eps),
      'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'One Piece' }),
    });
    // 58 in parts of 25 (eight left over make a part of their own); the second part has 20 not seen.
    expect(w.findAll('.parts button').map(b => b.text())).toEqual(['1–25', '26–5020', '51–58']);
    expect(w.findAll('.parts button')[1].classes()).toContain('on');
    expect(shownEps(w)).toHaveLength(25);
    await w.findAll('.parts button')[0].trigger('click');
    await flushPromises();
    expect(shownEps(w)[0]).toBe('E1000');
    expect(w.get('.parts-next button').text()).toBe('Continue with 26–50');
  });

  it('a long season without the choice is one list', async () => {
    const eps = Array.from({ length: 58 }, (_, i) => ep(1000 + i, i + 1));
    const w = await open('50', {
      'GET /library/metadata/50': md({ id: 50, ratingKey: '50', type: 'season', title: 'Season 1', index: 1, parentRatingKey: '30' }),
      'GET /library/metadata/50/children': md(...eps),
      'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'One Piece' }),
    });
    expect(w.find('.parts').exists()).toBe(false);
    expect(shownEps(w)).toHaveLength(58);
  });

  it('not found; the server down', async () => {
    let w = await open('99', { 'GET /library/metadata/99': md() });
    expect(w.get('.err').text()).toBe('Not found');
    w.unmount();
    w = await open('98', { 'GET /library/metadata/98': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
  });
});
