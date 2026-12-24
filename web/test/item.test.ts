// A title's page (views/ItemView.vue): the heading, a show's season chosen and remembered, its episodes, a long
// season in parts, not found; the facts, crew and links, playing and resuming, watched / favorite / watchlist,
// merged versions, trailers and extras, chapters, the background, the next episode, picking episodes, music.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, askAhead, getAhead, session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import ItemView from '../src/views/ItemView.vue';
import { fakeServer, json, type Answer } from './server';

let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: {
    teleport: true, EditDetails: true, ScoreBadges: true, ActivityRow: true, MediaPanel: true, StarRating: true, Icon: true, PickBar: true, EpisodeNav: true, TrackPicker: true,
    ItemMenu: { template: '<span class="menu"></span>', methods: { openAt() {} } },
    PosterRow: { props: ['title', 'items'], template: '<section class="prow">{{ title }}<slot /></section>' },
  },
};
const md = (...items: Record<string, unknown>[]) => ({ MediaContainer: { Metadata: items } });
const ep = (id: number, index: number | null, x: Record<string, unknown> = {}) => ({ id, ratingKey: String(id), type: 'episode', title: 'E' + id, index, parentIndex: 1, grandparentRatingKey: '30', ...x });
async function open(id: string, routes: Record<string, Answer>) {
  fakeServer({ 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...routes });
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
  it('a title seen already says so under its poster', async () => {
    let w = await open('10', { 'GET /library/metadata/10': md({ id: 10, ratingKey: '10', type: 'movie', title: 'Red One', viewCount: 1 }) });
    expect(w.get('.seen-cap').text()).toBe('Watched');
    w.unmount();
    w = await open('11', { 'GET /library/metadata/11': md({ id: 11, ratingKey: '11', type: 'movie', title: 'Heat' }) });
    expect(w.find('.seen-cap').exists()).toBe(false);
  });

  it('asked for ahead from its poster, the page asks no second time; after a change it does', async () => {
    const calls = fakeServer({ 'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'Lost' }), 'GET /library/metadata/30/children': md(), 'PUT /x': {} });
    const show = { id: 30, type: 'show', title: 'Lost' } as Item;
    const n = () => calls.filter(c => c.path === '/library/metadata/30').length;
    askAhead(show); askAhead(show);
    await getAhead('/library/metadata/30');
    expect(n()).toBe(1);
    await getAhead('/library/metadata/30');
    expect(n()).toBe(2);
    askAhead(show);
    await api('PUT', '/x');
    await getAhead('/library/metadata/30');
    expect(n()).toBe(4);
  });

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
    // Nothing seen: how many there are; all seen: with a tick.
    expect(w.findAll('.stabs:not(.parts) button small').map(x => x.text())).toEqual(['2', '✓ 2', '2']);
    await w.findAll('.stabs:not(.parts) button')[1].trigger('click');
    await flushPromises();
    expect(shownEps(w)).toEqual(['E410', 'E411']);
    w.unmount();
    // Back on the show: the season chosen.
    w = await open('30', routes);
    expect(seasons(w).find(s => s[1])?.[0]).toContain('Season 1');
    w.unmount();
    // As posters (Settings → Account): each opens its own page, with its count under it; no episodes here.
    session.me = { id: 1, username: 'anna', admin: false, prefs: { seasonView: 'posters' } } as never;
    w = await open('30', routes);
    expect(seasons(w)).toEqual([]);
    expect(shownEps(w)).toEqual([]);
    expect(w.findAll('.season-grid a.card').map(c => [c.attributes('href'), c.get('.s').text()])).toEqual([['#/item/40', '2'], ['#/item/41', '✓ 2'], ['#/item/42', '2']]);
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

describe("a title's page: what it shows and what its buttons do", () => {
  const movie = (x: Record<string, unknown> = {}) => ({
    id: 10, ratingKey: '10', type: 'movie', title: 'Heat', year: 1995, editionTitle: "Director's Cut", duration: 10200000, rating: 8.3, librarySectionID: 1, studio: 'Warner',
    summary: 'Cops and robbers.', genres: ['Krimi', 'Drama'], contentRating: 'FSK 16',
    extra: { directors: ['Michael Mann'], writers: ['Michael Mann'], original_title: 'Heat (1995)', collections: ['Mann', 'Krimis'], ids: { imdb: 'tt0113277', tmdb: 949 },
      cast: [{ name: 'Al Pacino', role: 'Hanna', thumb: '/p/1.jpg', key: '5', count: 3 }, { name: 'Robert De Niro', role: 'McCauley' }] },
    Media: [{ id: 10, height: 1080, size: 8e9 }], ...x,
  });
  const where = () => { const r = router.currentRoute.value; return [r.name, r.params.id, { ...r.query }]; };
  const button = (w: VueWrapper, text: string) => w.findAll('button').find(b => b.text() === text || b.attributes('title') === text)!;

  it('a site whose score above links to it is not among the links again', async () => {
    const ratings = { tmdb: { score: '7.8/10', url: 'https://www.themoviedb.org/movie/949' }, rotten_tomatoes: { score: '88%', url: 'https://www.rottentomatoes.com/m/heat' },
      imdb: { score: '8.3/10' } };
    const w = await open('10', { 'GET /library/metadata/10': md(movie({ extra: { ...movie().extra, ratings } })) });
    expect(w.findAll('.links a').map(a => a.attributes('href'))).toEqual(['https://www.imdb.com/title/tt0113277', 'https://letterboxd.com/tmdb/949']);
  });

  it("a movie's facts, crew, studio, original title, collections and links to other sites", async () => {
    const w = await open('10', { 'GET /library/metadata/10': md(movie()) });
    expect(w.get('h1').text()).toBe('Heat');
    expect(w.get('.info > .dim').text()).toBe("FSK 161995 · Director's Cut · 2 h 50 min · ★ 8.3");
    expect(w.findAll('.tag').map(g => g.text())).toEqual(['Krimi', 'Drama']);
    expect(w.findAll('.kv > div').map(d => d.text())).toEqual(['Directed by', 'Michael Mann', 'Written by', 'Michael Mann', 'Studio', 'Warner', 'Original title', 'Heat (1995)', 'Collections', 'Mann, Krimis']);
    expect(w.findAll('.kv a').map(a => a.attributes('href'))).toEqual(['#/library/1?collection=Mann', '#/library/1?collection=Krimis']);
    // (Each name after its logo.)
    const ownText = (a: { element: Element }) => [...a.element.childNodes].filter(n => n.nodeType === 3).map(n => n.textContent).join('').trim();
    expect(w.findAll('.links a').map(a => [ownText(a), a.attributes('href')])).toEqual([
      ['IMDb', 'https://www.imdb.com/title/tt0113277'], ['TMDB', 'https://www.themoviedb.org/movie/949'],
      ['Rotten Tomatoes', 'https://www.rottentomatoes.com/search?search=Heat'], ['Letterboxd', 'https://letterboxd.com/tmdb/949'],
    ]);
    expect(w.findAll('.links .link-mark')).toHaveLength(4);
    // The cast: a picture or the initials, the role, how often in this library.
    const people = w.findAll('.person');
    expect(people.map(p => p.find('b').text())).toEqual(['Al Pacino', 'Robert De Niro']);
    expect(people[0].text()).toContain('3 in this library');
    expect(people[1].get('.initials').text()).toBe('RD');
    expect(people[1].attributes('href')).toBe('#/person/byname?name=Robert+De+Niro');
  });

  it('without a plot the owner learns why: being looked up, not found, or the match removed', async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    const note = async (extra: Record<string, unknown>) => {
      w?.unmount();
      const p = await open('10', { 'GET /library/metadata/10': md(movie({ summary: '', extra })) });
      return p.find('.info p.dim').exists() ? p.get('.info p.dim').text() : '';
    };
    expect(await note({})).toBe('Details are being looked up online…');
    expect(await note({ metadata_status: 'unmatched' })).toContain('No details were found online');
    expect(await note({ unmatched_by_hand: true })).toContain('The match was removed');
    expect(await note({ metadata_source: 'tmdb' })).toBe('');
    session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
    expect(await note({})).toBe('');
  });

  it('play from the start, resume, or from the start again; nothing to play when the file is gone', async () => {
    let w = await open('10', { 'GET /library/metadata/10': md(movie()) });
    await button(w, '▶ Play').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '10', { t: '0' }]);
    w.unmount();
    w = await open('10', { 'GET /library/metadata/10': md(movie({ viewOffset: 754000 })) });
    await button(w, '▶ Resume from 12:34').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '10', { t: '754' }]);
    await button(w, '▶ Play from start').trigger('click');
    await flushPromises();
    expect(where()[2]).toEqual({ t: '0' });
    // The poster plays too.
    await w.get('.poster-col .poster').trigger('click');
    await flushPromises();
    expect(where()[2]).toEqual({ t: '754' });
    w.unmount();
    w = await open('10', { 'GET /library/metadata/10': md(movie({ missing: true })) });
    expect(button(w, 'Unavailable').attributes('disabled')).toBeDefined();
    expect(w.findAll('button').some(b => b.text() === '▶ Play')).toBe(false);
  });

  it('watched, favorite and watchlist are switched on the server and on the page', async () => {
    let watched = false;
    const w = await open('10', {
      'GET /library/metadata/10': () => md(movie({ viewCount: watched ? 1 : 0 })),
      'POST /:/scrobble': () => { watched = true; return {}; }, 'POST /:/unscrobble': () => { watched = false; return {}; },
      'PUT /api/items/10/favorite': {}, 'PUT /api/items/10/watchlist': {},
    });
    await button(w, 'Mark as watched').trigger('click');
    await flushPromises();
    expect(button(w, 'Mark as unwatched').classes('on')).toBe(true);
    await button(w, 'Mark as unwatched').trigger('click');
    await flushPromises();
    expect(button(w, 'Mark as watched').classes('on')).toBe(false);
    await button(w, 'Add to favorites').trigger('click');
    await flushPromises();
    expect(button(w, 'Remove from favorites').classes('on')).toBe(true);
    await button(w, 'Add to watchlist').trigger('click');
    await flushPromises();
    expect(button(w, 'Remove from watchlist').classes('on')).toBe(true);
    const sent = (fetch as unknown as { mock: { calls: [string, RequestInit?][] } }).mock.calls.filter(c => c[1]?.method && c[1].method !== 'GET').map(c => [c[1]!.method, c[0], c[1]!.body]);
    expect(sent).toEqual([
      ['POST', '/:/scrobble?key=10', undefined], ['POST', '/:/unscrobble?key=10', undefined],
      ['PUT', '/api/items/10/favorite', '{"favorite":true}'], ['PUT', '/api/items/10/watchlist', '{"watchlist":true}'],
    ]);
  });

  it('merged versions: the chosen one plays and is kept for the title', async () => {
    const m = movie({ Media: [{ id: 10, height: 1080, size: 8e9 }, { id: 11, height: 2160, edition: 'Remaster' }] });
    let w = await open('10', { 'GET /library/metadata/10': md(m) });
    const sel = w.get('select[aria-label="Version"]');
    expect(sel.findAll('option').map(o => o.text())).toEqual(['1080p · 8.0 GB', '4K · Remaster']);
    await sel.setValue('1');
    expect(localStorage.getItem('version:10')).toBe('1');
    await button(w, '▶ Play').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '11', { t: '0' }]);
    w.unmount();
    w = await open('10', { 'GET /library/metadata/10': md(m) });
    expect((w.get('select[aria-label="Version"]').element as HTMLSelectElement).value).toBe('1');
  });

  it('the trailer: a file beside the movie plays, else the online one opens in a box; the extras row has both', async () => {
    const online = { trailers: [{ key: 'abc', name: 'Teaser 1', type: 'Teaser', site: 'YouTube' }, { key: '' }] };
    let w = await open('10', { 'GET /library/metadata/10': md(movie({ extra: { ...movie().extra, ...online } })) });
    await button(w, '▶ Trailer').trigger('click');
    await flushPromises();
    expect(w.get('.yt iframe').attributes('src')).toBe('https://www.youtube-nocookie.com/embed/abc?autoplay=1&rel=0');
    expect(w.text()).toContain('Online video from YouTube');
    expect(w.findAll('.extra .t').map(e => e.text())).toEqual(['Teaser 1']);
    expect(w.findAll('.extra .s').map(e => e.text())).toEqual(['Teaser · online']);
    w.unmount();
    const Extras = [{ id: 50, type: 'clip', title: 'Trailer', extraType: 'trailer', duration: 120000 }, { id: 51, type: 'clip', title: 'Making of', extraType: 'behindthescenes' }];
    w = await open('10', { 'GET /library/metadata/10': md(movie({ Extras, extra: { ...movie().extra, ...online } })) });
    expect(w.findAll('.extra .s').map(e => e.text())).toEqual(['Trailer · 2 min', 'Behind the scenes', 'Teaser · online']);
    await button(w, '▶ Trailer').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '50', { t: '0' }]);
    await w.findAll('.extra .poster')[1].trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '51', { t: '0' }]);
  });

  it('the chapters with their stills under the title\'s own ticket; one plays from its start', async () => {
    const w = await open('10', {
      'GET /library/metadata/10': md(movie()),
      'GET /library/metadata/10/chapters': { MediaContainer: { Chapter: [{ index: 1, title: 'Chapter 1', start: 0, thumb: '/c/1.jpg' }, { index: 2, title: 'Bank', start: 3723000 }] } },
    });
    expect(w.findAll('.extra .s').map(s => s.text())).toEqual(['0:00', '1:02:03']);
    expect(w.get('.extra img').attributes('src')).toContain('/c/1.jpg');
    expect(w.get('.extra img').attributes('src')).toContain('tk');
    await w.findAll('.extra .poster')[1].trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '10', { t: '3723' }]);
  });

  it('the background steps through whole page, at the top and colours only, kept; the cast size too', async () => {
    const w = await open('10', { 'GET /library/metadata/10': md(movie()) });
    const btn = () => w.get('.crumbs .ep-btn');
    expect(btn().attributes('title')).toBe('Background: whole page');
    await btn().trigger('click');
    expect([btn().attributes('title'), localStorage.getItem('artBg'), w.get('img.hero').classes('top')]).toEqual(['Background: at the top', 'top', true]);
    await btn().trigger('click');
    expect([btn().attributes('title'), localStorage.getItem('artBg'), btn().attributes('aria-pressed')]).toEqual(['Background: colours only', '0', 'false']);
    await btn().trigger('click');
    expect(localStorage.getItem('artBg')).toBe('1');
    await w.get('input.cast-size').setValue('1.2');
    expect(localStorage.getItem('castSize')).toBe('1.2');
    expect(document.documentElement.style.getPropertyValue('--cast-size')).toBe('1.2');
  });

  it("a show plays its next episode (one begun first) and names it under the poster", async () => {
    const show = { id: 30, ratingKey: '30', type: 'show', title: 'Serie', leafCount: 3, viewedLeafCount: 1 };
    const s1 = { id: 31, ratingKey: '31', type: 'season', title: 'Season 1', index: 1, leafCount: 3, viewedLeafCount: 1 };
    const eps = [ep(1, 1, { viewCount: 1 }), ep(2, 2), ep(3, 3, { viewOffset: 60000 })];
    const w = await open('30', {
      'GET /library/metadata/30': md(show), 'GET /library/metadata/30/children': md(s1), 'GET /library/metadata/31/children': md(...eps),
      'GET /library/metadata/30/allLeaves': md(...eps),
    });
    expect(w.get('.poster-cap').text()).toBe('Current — S1 · E3');
    expect(w.get('.poster-cap').attributes('href')).toBe('#/item/3');
    expect(w.get('h2').text()).toBe('Episodes · Season 1');
    await button(w, '▶ Play next episode').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '3', { t: '60' }]);
  });

  it("an episode after a long break: the last minutes of the one before, then this one from where it stopped", async () => {
    const w = await open('2', { 'GET /library/metadata/2': md(ep(2, 2, { viewOffset: 30000, catchUp: { id: 1, from: 1200000, to: 1380000, index: 1, parentIndex: 1 } })) });
    expect(button(w, 'What happened so far').attributes('title')).toBe('The last minutes of S1E1 before its credits, then this episode');
    await button(w, 'What happened so far').trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '1', { t: '1200', until: '1380', then: '2', at: '30' }]);
  });

  it('episodes picked with Ctrl or their circle, all, and Escape clears; a plain click opens the episode', async () => {
    const season = { id: 31, ratingKey: '31', type: 'season', title: 'Season 1', index: 1, parentRatingKey: '30' };
    const w = await open('31', { 'GET /library/metadata/31': md(season), 'GET /library/metadata/31/children': md(ep(1, 1), ep(2, 2), ep(3, 3)), 'GET /library/metadata/30': md({ id: 30, type: 'show', title: 'Serie' }) });
    const picked = () => (w.findComponent({ name: 'PickBar' }).exists() ? (w.findComponent({ name: 'PickBar' }).props('items') as { id: number }[]).map(i => i.id) : []);
    const posters = () => w.findAll('.ep-card .poster');
    await posters()[0].trigger('click', { ctrlKey: true });
    expect(picked()).toEqual([1]);
    await posters()[2].trigger('click', { shiftKey: true });
    expect(picked()).toEqual([1, 2, 3]);
    await w.findAll('.ep-card .pick')[1].trigger('click');
    expect(picked()).toEqual([1, 3]);
    expect(w.findAll('.ep-card').map(c => c.classes('picked'))).toEqual([true, false, true]);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(picked()).toEqual([]);
    await w.findAll('.ep-card .pick')[0].trigger('click');
    w.findComponent({ name: 'PickBar' }).vm.$emit('all');
    await flushPromises();
    expect(picked()).toEqual([1, 2, 3]);
    w.findComponent({ name: 'PickBar' }).vm.$emit('clear');
    await flushPromises();
    await posters()[1].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/item/2');
    // The episode's play button plays it.
    await w.findAll('.ep-card button.play')[2].trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '3', { t: '0' }]);
  });

  it("an artist's releases by kind; an album's songs play from the one chosen; shuffled play", async () => {
    let w = await open('60', {
      'GET /library/metadata/60': md({ id: 60, type: 'artist', title: 'Band', leafCount: 4 }),
      'GET /library/metadata/60/children': md({ id: 61, type: 'album', title: 'A' }, { id: 62, type: 'album', title: 'S', releaseType: 'single' }, { id: 63, type: 'album', title: 'B', releaseType: 'album' }),
    });
    expect(w.findAll('.prow').map(r => r.text())).toEqual(['Albums', 'Singles']);
    w.unmount();
    const songs = [{ id: 71, type: 'track', title: 'Eins', index: 1, duration: 180000 }, { id: 72, type: 'track', title: 'Zwei', index: 2, viewCount: 1 }, { id: 73, type: 'track', title: 'Drei', missing: true }];
    w = await open('70', { 'GET /library/metadata/70': md({ id: 70, type: 'album', title: 'A', leafCount: 3 }), 'GET /library/metadata/70/children': md(...songs), 'GET /library/metadata/70/allLeaves': md(...songs) });
    expect(w.findAll('.songs .ep b').map(b => b.text())).toEqual(['1. Eins', '2. Zwei', 'Drei']);
    expect(w.findAll('.songs .ep .dim').map(d => d.text())).toEqual(['3 min', '✓ watched', 'Unavailable']);
    expect(w.findAll('.songs .gone-ico')).toHaveLength(1);
    await w.findAll('.songs button.primary')[1].trigger('click');
    await flushPromises();
    expect(where()).toEqual(['play', '72', { t: '0', queue: '1' }]);
    await button(w, '▶ Play').trigger('click');
    await flushPromises();
    expect(where()[1]).toBe('71');
    await button(w, 'Shuffle').trigger('click');
    await flushPromises();
    expect(where()[2]).toEqual({ t: '0', queue: '1' });
  });
});
