// Statistics (views/StatsView.vue): the totals, the streaks, the comparison with the time before, the charts'
// buckets, the ranked lists, the range and the person chosen.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import StatsView from '../src/views/StatsView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const charts: { buckets?: { label: string, parts: Record<string, number> }[], grid?: number[][] }[] = [];
const global = {
  plugins: [router],
  stubs: {
    BarChart: { props: ['buckets', 'keys', 'fmt'], setup(p: { buckets: unknown }) { charts.push({ buckets: p.buckets as never }); }, template: '<div class="bar-chart"></div>' },
    HeatChart: { props: ['grid', 'fmt'], setup(p: { grid: unknown }) { charts.push({ grid: p.grid as never }); }, template: '<div class="heat-chart"></div>' },
  },
};
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const tile = (w: VueWrapper, label: string) => w.findAll('.tile').find(x => x.get('.lbl').text() === label);

// Today is Sunday 6 December 2026, 20:00 here.
const NOW = new Date(2026, 11, 6, 20, 0, 0);
const at = (daysAgo: number, hour: number) => new Date(2026, 11, 6 - daysAgo, hour, 0, 0).getTime() / 1000;
const STATS = {
  from: at(29, 0), size: 5, minutes: 450,
  // [at, id, kind, minutes]: today, yesterday, the day before (a streak of 3), and two on one day a week ago.
  plays: [[at(7, 21), 1, 'movie', 120], [at(7, 23), 2, 'episode', 45], [at(2, 21), 3, 'episode', 45], [at(1, 21), 4, 'movie', 150], [at(0, 21), 5, 'episode', 90]],
  prev: [[at(40, 21), 'movie', 100], [at(41, 21), 'movie', 100]],
  shows: [{ id: 30, title: 'Lost', plays: 3, minutes: 180 }, { id: 31, title: 'Dark', plays: 1, minutes: 240 }],
  movies: [], genres: [{ genre: 'Drama', plays: 4, minutes: 300 }],
  users: [{ id: 1, username: 'anna', plays: 4, minutes: 400 }, { id: 2, username: 'ben', display_name: 'Ben', plays: 1, minutes: 50 }],
  marathon: { at: at(7, 21), minutes: 165, plays: 2, user: 'anna' },
};

async function open(more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/stats/plays': STATS, 'GET /api/users': { users: [{ id: 2, username: 'ben', display_name: 'Ben' }] },
    'GET /api/dashboard/stats': { samples: [], step: 3600 }, ...more });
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
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('statistics', () => {
  it('the totals, the streak up to today and the comparison with the time before', async () => {
    const w = await open();
    expect(calls[0].path).toBe('/api/stats/plays?days=365');
    expect(tile(w, 'Watched')!.get('.val').text()).toBe('7 h 30 min');
    expect(tile(w, 'Watched')!.get('.note').text()).toBe('5 viewings');
    expect(tile(w, 'Movies')!.get('.val').text()).toBe('2');
    expect(tile(w, 'Episodes')!.get('.val').text()).toBe('3');
    expect(tile(w, 'Days with viewing')!.get('.val').text()).toBe('4');
    // 450 minutes against 200 the year before: +125 %; two movies against two: ± 0 %.
    expect(tile(w, 'Watched')!.get('.delta').text()).toBe('▲ +125 % vs. the year before');
    expect(tile(w, 'Movies')!.get('.delta').text()).toBe('± 0 % vs. the year before');
    // Episodes: none before, so no comparison.
    expect(tile(w, 'Episodes')!.find('.delta').exists()).toBe(false);
    expect(tile(w, 'Longest streak')!.get('.val').text()).toBe('3 days');
    expect(tile(w, 'Longest streak')!.get('.note').text()).toBe('Now 3 days in a row');
    expect(tile(w, 'Favourite time')!.get('.val').text()).toMatch(/^(09|9):00\sPM$|^21:00$/);
    expect(tile(w, 'Longest marathon')!.get('.note').text()).not.toContain('anna');  // only the owner sees who
  });

  it('per day from the first viewing, its day too (later in the day than now); the times of day by weekday and hour', async () => {
    await open();
    const bar = charts.find(c => c.buckets)!.buckets!;
    expect(bar).toHaveLength(8);
    expect(bar.at(-1)!.parts).toEqual({ movie: 0, episode: 1.5, other: 0 });
    expect(bar[0].parts).toEqual({ movie: 2, episode: 0.75, other: 0 });
    const grid = charts.find(c => c.grid)!.grid!;
    expect(grid[6][21]).toBe(1.5 + 2);  // Sundays at nine: today and a week ago
  });

  it('the most watched, by hours or by viewings, kept for the next time', async () => {
    const w = await open();
    const shows = () => w.findAll('.panel').find(p => p.text().startsWith('Most watched shows'))!.findAll('li').map(l => l.get('a').text());
    expect(shows()).toEqual(['Dark', 'Lost']);
    await button(w, 'Viewings').trigger('click');
    expect(shows()).toEqual(['Lost', 'Dark']);
    expect(localStorage.getItem('vue-statsMetric')).toBe('plays');
    expect(w.findAll('.panel').find(p => p.text().startsWith('Most watched movies'))!.text()).toContain('No viewings in this time.');
  });

  it('another range is asked for and kept', async () => {
    const w = await open();
    await button(w, '30 days').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/stats/plays?days=30');
    expect(localStorage.getItem('vue-statsDays')).toBe('30');
    expect(tile(w, 'Watched')!.get('.delta').text()).toBe('▲ +125 % vs. the 30 days before');
  });

  it("the owner: everyone's, who watches how much, one person picked", async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    const w = await open();
    expect(calls.map(c => c.path)).toContain('/api/dashboard/stats?range=30d');
    const who = w.findAll('.panel').find(p => p.text().startsWith('Who watches how much'))!;
    expect(who.findAll('li').map(l => l.text())).toEqual(['anna4 viewings · 6 h 40 min watched', 'Ben1 viewings · 50 min watched']);
    expect(tile(w, 'Longest marathon')!.get('.note').text()).toContain('· anna');
    await w.get('select').setValue('2');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/stats/plays?days=365&user=2');
    expect(w.findAll('.panel').some(p => p.text().startsWith('Who watches how much'))).toBe(false);
  });

  it('nothing watched; the server down', async () => {
    let w = await open({ 'GET /api/stats/plays': { ...STATS, size: 0, minutes: 0, plays: [], prev: [], shows: [], marathon: undefined } });
    expect(tile(w, 'Watched')!.get('.val').text()).toBe('0 min');
    expect(tile(w, 'Longest streak')).toBeUndefined();
    expect(tile(w, 'Favourite time')).toBeUndefined();
    w = await open({ 'GET /api/stats/plays': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
  });
});
