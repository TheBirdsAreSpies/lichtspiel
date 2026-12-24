// Statistics (views/StatsView.vue) beyond stats.test.ts: the people, decades and countries, what was watched more
// than once, the shows going and given up, how much of the library was ever watched, weeks and months on a
// long range, a streak that is over, the server's load by hour for the owner.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import StatsView from '../src/views/StatsView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const charts: { buckets?: { label: string, tip?: string, parts: Record<string, number> }[] }[] = [];
const global = {
  plugins: [router],
  stubs: {
    BarChart: { props: ['buckets', 'keys', 'fmt'], setup(p: { buckets: unknown }) { charts.push({ buckets: p.buckets as never }); }, template: '<div class="bar-chart"></div>' },
    HeatChart: { props: ['grid', 'fmt'], template: '<div class="heat-chart"></div>' },
  },
};
const panel = (w: VueWrapper, title: string) => w.findAll('.panel').find(p => p.text().startsWith(title))!;
const tile = (w: VueWrapper, label: string) => w.findAll('.tile').find(x => x.get('.lbl').text() === label);
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

// Today is Sunday 6 December 2026, 20:00 here.
const NOW = new Date(2026, 11, 6, 20, 0, 0);
const at = (daysAgo: number, hour: number) => new Date(2026, 11, 6 - daysAgo, hour, 0, 0).getTime() / 1000;
const title = (id: number, name: string, plays: number, minutes: number, more: object = {}) => ({ id, title: name, plays, minutes, ...more });
const STATS = {
  from: at(3000, 0), size: 4, minutes: 4000,
  // A streak of two days long ago, and nothing for weeks since.
  plays: [[at(500, 21), 1, 'movie', 2000], [at(400, 21), 2, 'movie', 1000], [at(399, 21), 3, 'other', 500], [at(30, 9), 4, 'episode', 500]],
  shows: [], movies: [], genres: [], users: [],
  cast: [
    { name: 'Al Pacino', key: '10', thumb: '/p/10', plays: 3, minutes: 3000, movies: 2, titles: [title(1, 'Heat', 1, 2000, { year: 1995 }), title(2, '', 2, 1000)] },
    { name: 'Robert De Niro', photo: 'https://img/rdn.jpg', plays: 1, minutes: 100, movies: 1, shows: 1 },
    { name: 'Val Kilmer', plays: 1, minutes: 50, shows: 2 },
  ],
  directors: [{ name: 'Michael Mann', key: '20', plays: 2, minutes: 3000, movies: 1, titles: [title(1, 'Heat', 2, 3000)] }, { name: 'Ridley Scott', plays: 1, minutes: 30, shows: 1 }],
  decades: [{ decade: 1990, plays: 2, minutes: 3000 }, { decade: 2010, plays: 3, minutes: 600 }],
  countries: [{ name: 'Vereinigte Staaten', plays: 4, minutes: 3500 }],
  rewatched: [title(1, 'Heat', 2, 300, { year: 1995 }), title(5, 'Pilot', 3, 100, { show: 'Lost', season: 1, episode: 1 }), title(6, '', 2, 400)],
  progress: { done: 2, going: 1, dropped: 3, shows: [{ ...title(30, 'Dark', 0, 0), watched: 10, total: 26, user: 'ben' }] },
  library: { movies: 200, movies_seen: 50, episodes: 0, episodes_seen: 0, shows: 10, shows_done: 2, never: [{ ...title(7, 'Ronin', 0, 0, { year: 1998 }), added_at: at(900, 12) }] },
};

async function open(stats: object = STATS, more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/stats/plays': stats, 'GET /api/users': [{ id: 2, username: 'ben' }], 'GET /api/dashboard/stats': { samples: [], step: 3600 }, ...more });
  charts.length = 0;
  const w = mount(StatsView, { global: global as never });
  await flushPromises();
  return w;
}

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
});
afterEach(() => { vi.useRealTimers(); });

describe('statistics, the rest', () => {
  it('everything: per month; days around the clock; a streak that is over says until when', async () => {
    localStorage.setItem('vue-statsDays', '3660');
    const w = await open();
    expect(calls[0].path).toBe('/api/stats/plays?days=3660');
    expect(tile(w, 'Watched')!.get('.note').text()).toBe('4 viewings · 3 days nonstop');
    expect(tile(w, 'Longest streak')!.get('.val').text()).toBe('2 days');
    expect(tile(w, 'Longest streak')!.get('.note').text()).toMatch(/^Up to /);
    const bar = charts.find(c => c.buckets)!.buckets!;
    expect(bar[0].tip).toMatch(/2025/);  // months, the first one of the first viewing
    expect(bar.length).toBeGreaterThan(12);
    expect(bar.length).toBeLessThan(20);
  });

  it('more than 90 days of viewing: per week', async () => {
    await open({ ...STATS, from: at(120, 0), plays: [[at(120, 21), 1, 'movie', 100]] });
    const bar = charts.find(c => c.buckets)!.buckets!;
    expect(bar[0].tip).toMatch(/^Week of /);
  });

  it('the actors and directors: their titles open below them; a picture that fails gives the initials', async () => {
    const w = await open();
    const cast = panel(w, 'Actors watched most');
    expect(cast.findAll(':scope > ol > li').map(l => l.find('.grow').text())).toEqual(['Al Pacino', 'Robert De Niro', 'Val Kilmer']);
    expect(cast.text()).toContain('1 movie · 1 show');
    expect(cast.text()).toContain('2 shows');
    expect(cast.get('a').attributes('href')).toContain('/person/10');
    expect(cast.findAll('a').map(a => a.attributes('href') || '').some(h => h.includes('/person/byname') && h.includes('Robert'))).toBe(true);
    // Al Pacino: more than a day around the clock, said when the pointer rests on it.
    expect(cast.find('.amount').attributes('title')).toBe('2.1 days');
    const more = cast.get('button.titles');
    expect(more.text()).toBe('2 movies ▾');
    await more.trigger('click');
    expect(cast.get('li.sub').text()).toContain('Heat');
    expect(cast.get('li.sub').text()).toContain('(removed)');
    expect(more.attributes('aria-expanded')).toBe('true');
    await more.trigger('click');
    expect(cast.find('li.sub').exists()).toBe(false);
    // De Niro's picture does not load: his initials instead.
    await cast.findAll('img').find(i => i.attributes('src') === 'https://img/rdn.jpg')!.trigger('error');
    expect(cast.findAll('.initials').map(i => i.text())).toEqual(['RD', 'VK']);

    const dirs = panel(w, 'Directors and creators');
    expect(dirs.get('.meter span').attributes('style')).toContain('width: 100.0%');
    await dirs.get('button.titles').trigger('click');
    expect(dirs.get('li.sub').text()).toContain('Heat');
    expect(dirs.text()).toContain('1 show');
  });

  it('decades, countries and what was watched more than once (most often first)', async () => {
    const w = await open();
    expect(panel(w, 'Decades').findAll('li').map(l => l.find('.grow').text())).toEqual(['1990s', '2010s']);
    await button(w, 'Viewings').trigger('click');
    expect(panel(w, 'Decades').findAll('li').map(l => l.find('.grow').text())).toEqual(['2010s', '1990s']);
    expect(panel(w, 'Countries').text()).toContain('Vereinigte Staaten');
    const again = panel(w, 'Watched more than once').findAll('li').map(l => l.text());
    expect(again[0]).toBe('PilotLost · S1 E13×');
    expect(again[1]).toBe('(removed)2×');
    expect(again[2]).toBe('Heat19952×');
  });

  it('the shows: finished, going, given up; and how much of the library was ever watched', async () => {
    const w = await open();
    const shows = panel(w, 'Shows');
    expect(shows.text()).toContain('2 finished · 1 going · 3 given up');
    expect(shows.text()).toContain('10/26 watched · ben');
    const lib = panel(w, 'The library');
    expect(lib.text()).toContain('Ever watched');
    expect(lib.text()).toContain('50 of 200 · 25 %');
    expect(lib.text()).toContain('0 of 0 · 0 %');  // no episodes: nothing divided by none
    expect(lib.text()).toContain('Longest in the library and never watched');
    expect(lib.text()).toContain('Ronin');
  });

  it('nothing in the lists: each says so', async () => {
    const w = await open({ ...STATS, cast: [], directors: undefined, decades: [], countries: [], rewatched: [], progress: { done: 0, going: 0, dropped: 0, shows: [] }, library: { ...STATS.library, never: [] } });
    for (const p of ['Actors watched most', 'Directors and creators', 'Decades', 'Countries', 'Watched more than once']) {
      expect(panel(w, p).text(), p).toContain('No viewings in this time.');
    }
    expect(panel(w, 'Shows').text()).toContain('No show is going at the moment.');
    expect(panel(w, 'The library').text()).not.toContain('never watched');
  });

  it('the owner: the server\'s load by hour of the day, from steps of two hours; the people as a plain list', async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    const nine = new Date(2026, 11, 5, 21, 0, 0).getTime() / 1000;
    const w = await open(STATS, {
      'GET /api/dashboard/stats': { step: 7200, samples: [{ at: nine, cpu: 40, streams: 2, transcodes: 1 }, { at: nine + 86400, cpu: 20, streams: 0 }, { at: nine + 3600 }] },
    });
    expect(w.findAll('select option').map(o => o.text())).toEqual(['Everyone', 'ben']);
    expect(panel(w, 'The library').text()).toContain('Ever watched by anyone');
    const load = charts.at(-1)!.buckets!;
    expect(load).toHaveLength(24);
    expect(load[21].parts.cpu).toBe(30);
    expect(load[22].parts.cpu).toBe(30);
    expect(load[23].parts.cpu).toBe(0);
    expect(load[21].tip).toContain('1.0 streams, 0.5 converted on average');
  });

  it('the owner: nothing measured yet, or the load not to be had', async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    let w = await open();
    expect(panel(w, 'Load on the server by time of day').text()).toContain('Nothing measured yet.');
    w = await open(STATS, { 'GET /api/dashboard/stats': json({ error: 'No samples' }, 500) });
    expect(panel(w, 'Load on the server by time of day').text()).toContain('No samples');
  });
});
