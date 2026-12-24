// The calendar (views/CalendarView.vue), a room's link (views/TogetherView.vue) and a person (views/PersonView.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { tg } from '../src/together';
import { toastState } from '../src/toast';
import CalendarView from '../src/views/CalendarView.vue';
import TogetherView from '../src/views/TogetherView.vue';
import PersonView from '../src/views/PersonView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true, PosterCard: { props: ['item'], template: '<div class="card">{{ item.title }}</div>' } } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const iso = (days: number) => { const d = new Date(); d.setDate(d.getDate() + days); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
});
afterEach(() => vi.unstubAllGlobals());

describe('the calendar', () => {
  const ENTRIES = { today: iso(0), entries: [
    { kind: 'episode', show_id: 30, title: 'Lost', season: 2, episode: 5, name: 'Orientation', date: iso(0), thumb: '/t/30' },
    { kind: 'movie', title: 'Dune 3', year: 2026, note: 'in cinemas', date: iso(0), poster: 'https://img/d3.jpg', source: 'wishlist', wish: { kind: 'movie', id: 99 } },
    { kind: 'movie', title: 'Dune 3', year: 2026, note: 'digital release', date: iso(1), source: 'wishlist', wish: { kind: 'movie', id: 99 } },
    { kind: 'movie', title: 'Old', date: iso(1), source: 'wishlist', wish: { kind: 'movie', id: 7 }, wished: true },
  ] };
  async function open(more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /api/upcoming': ENTRIES, 'POST /api/plugins/wishlist/call/wish': { message: 'Wished for.' }, ...more });
    const w = mount(CalendarView, { global });
    await flushPromises();
    return w;
  }

  it('day by day, the next 90 days', async () => {
    const w = await open();
    expect(calls[0].path).toBe('/api/upcoming?days=90');
    expect(w.findAll('h2').map(h => h.text().split(' · ')[0])).toEqual(['Today', 'Tomorrow']);
    const today = w.findAll('.pp-items')[0].findAll('.pp-item');
    expect(today[0].get('a').attributes('href')).toContain('/item/30');
    expect(today[0].get('.dim').text()).toBe('S2 E5 · Orientation');
    expect(today[1].get('.dim').text()).toBe('2026 · In cinemas');
    expect(today[1].get('img').attributes('src')).toBe('https://img/d3.jpg');
    expect(w.findAll('.pp-noimg')).toHaveLength(2);
    expect(w.text()).toContain('✓ Wished');
  });

  it('wishing for a movie marks every date of it', async () => {
    const w = await open();
    await button(w, 'Wish for it').trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toEqual({ method: 'POST', path: '/api/plugins/wishlist/call/wish', body: { lang: 'en', args: { kind: 'movie', id: 99 } } });
    expect(w.findAll('button').filter(b => b.text() === 'Wish for it')).toHaveLength(0);
    expect(w.findAll('.pp-item').filter(r => r.text().includes('✓ Wished'))).toHaveLength(3);
    expect(toastState.text).toBe('Wished for.');
  });

  it("the plugin's refusal is said, and it can be wished for again", async () => {
    const w = await open({ 'POST /api/plugins/wishlist/call/wish': { error: 'Radarr is not set up.' } });
    await button(w, 'Wish for it').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Radarr is not set up.');
    expect(w.findAll('button').filter(b => b.text() === 'Wish for it')).toHaveLength(2);
    expect(w.findAll('button').every(b => b.attributes('disabled') === undefined)).toBe(true);
  });

  it('nothing coming; an error', async () => {
    let w = await open({ 'GET /api/upcoming': { today: iso(0), entries: [] } });
    expect(w.text()).toContain('Nothing is coming in the next 90 days.');
    w = await open({ 'GET /api/upcoming': json({ error: 'Server error' }, 500) });
    expect(w.get('.err').text()).toBe('Server error');
  });
});

describe("a room's link", () => {
  afterEach(() => { tg.code = ''; });

  it('joins and plays what the room plays, from where it is, paused if it is', async () => {
    calls = fakeServer({ 'GET /api/together/abc': { item: 7, position: 61500, paused: true, seq: 3, members: [] } });
    await router.push('/together/abc');
    mount(TogetherView, { props: { code: 'abc' }, global });
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/play/7'));
    expect(router.currentRoute.value.query).toEqual({ t: '61.5', together: '1', joined: '1', paused: '1' });
    expect(tg.code).toBe('abc');
  });

  it('a room that is gone says so', async () => {
    calls = fakeServer({ 'GET /api/together/old': json({ error: 'This room is closed.' }, 404) });
    const w = mount(TogetherView, { props: { code: 'old' }, global });
    await flushPromises();
    expect(w.text()).toBe('This room is closed.');
  });
});

describe('a person', () => {
  const PERSON = { key: 'p1', name: 'Al Pacino', thumb: '/p/1', size: 2, Metadata: [{ id: 10, type: 'movie', title: 'Heat', role: 'Vincent Hanna' }, { id: 11, type: 'movie', title: 'Insomnia' }] };
  const DETAILS = {
    name: 'Al Pacino', biography: 'An actor.', birthday: '1940-04-25', place_of_birth: 'New York', imdb_id: 'nm0000199',
    photos: [{ url: '/s1', full: '/f1' }, { url: '/s2', full: '/f2' }],
    credits: [
      { tmdb_id: 1, type: 'movie', title: 'Scarface', year: 1983, role: 'Tony', poster: 'https://img/s.jpg' },
      { tmdb_id: 2, type: 'movie', title: 'Heat', year: 1995, item: { id: 10, type: 'movie', title: 'Heat' } },
      { tmdb_id: 3, type: 'show', title: 'Hunters', year: 2020 },
    ],
  };
  async function open(id = 'p1', more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /library/people/p1': PERSON, 'GET /library/people/p1/details': DETAILS, ...more });
    const w = mount(PersonView, { props: { id }, global });
    await flushPromises();
    return w;
  }

  it('the photo, what of yours they are in and as whom, the facts from TMDB', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-12-06T12:00:00'));
    const w = await open();
    expect(w.get('h1').text()).toBe('Al Pacino');
    expect(w.text()).toContain('In 2 movies and shows in your libraries');
    expect(w.findAll('.grid')[0].findAll('.card').map(c => c.text())).toEqual(['Heat', 'Insomnia']);
    expect(w.get('.role').text()).toBe('as Vincent Hanna');
    expect(w.text()).toContain('Born April 25, 1940 (86)');
    expect(w.text()).toContain('New York');
    expect(w.get('.bio').text()).toBe('An actor.');
    expect(w.get('a.btn').attributes('href')).toBe('https://www.imdb.com/name/nm0000199/');
    vi.useRealTimers();
  });

  it('the filmography: yours first; one you do not have opens TMDB, IMDb and (movies) Letterboxd', async () => {
    const w = await open();
    expect(w.text()).toContain('1/3 in your libraries');
    const grid = w.findAll('.grid')[1];
    expect(grid.findAll('.card').map(c => c.find('.t').exists() ? c.get('.t').text() : c.text())).toEqual(['Heat', 'Scarface', 'Hunters']);
    await grid.findAll('.card.away')[1].trigger('click');
    expect(w.get('.modal').text()).toContain('Hunters · 2020');
    expect(w.findAll('.modal a').map(a => a.text())).toEqual(['TMDB ↗', 'IMDb ↗']);
    expect(w.get('.modal a').attributes('href')).toBe('https://www.themoviedb.org/tv/3');
    await button(w, 'Close').trigger('click');
    await button(w, 'List').trigger('click');
    expect(localStorage.getItem('vue-filmoView')).toBe('list');
    await w.findAll('.ep.li')[1].get('a').trigger('click');
    expect(w.findAll('.modal a').map(a => a.text())).toEqual(['TMDB ↗', 'IMDb ↗', 'Letterboxd ↗']);
    expect(w.findAll('.modal a')[1].attributes('href')).toBe('https://www.imdb.com/find/?s=tt&q=Scarface%201983');
  });

  it('the photos one after the other, not past the ends', async () => {
    const w = await open();
    await w.findAll('button.photo')[0].trigger('click');
    expect(w.get('.photo-big').attributes('src')).toBe('/f1');
    expect(button(w, '‹').attributes('disabled')).toBeDefined();
    await button(w, '›').trigger('click');
    expect(w.get('.photo-big').attributes('src')).toBe('/f2');
    expect(button(w, '›').attributes('disabled')).toBeDefined();
    expect(w.text()).toContain('2 / 2');
  });

  it('without TMDB the note why; reloading the details asks again', async () => {
    let w = await open('p1', { 'GET /library/people/p1/details': json({ error: 'TMDB is switched off' }, 404) });
    expect(w.get('.note').text()).toBe('TMDB is switched off');
    w = await open();
    await button(w, 'Reload details').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/library/people/p1/details?name=Al%20Pacino&refresh=1');
  });

  it('someone unknown', async () => {
    const w = await open('nobody');
    expect(w.get('.err').text()).toMatch(/not found/i);
  });

  it('going on to another person before the first has come: only the second is shown', async () => {
    let slow!: (v: unknown) => void;
    calls = fakeServer({
      'GET /library/people/p1': () => new Promise(r => { slow = r; }),
      'GET /library/people/p1/details': DETAILS,
      'GET /library/people/p2': { key: 'p2', name: 'Robert De Niro', size: 1, Metadata: [{ id: 10, type: 'movie', title: 'Heat' }] },
      'GET /library/people/p2/details': { name: 'Robert De Niro', photos: [], credits: [], biography: 'Another actor.' },
    });
    const w = mount(PersonView, { props: { id: 'p1' }, global });
    await flushPromises();
    await w.setProps({ id: 'p2' });
    await flushPromises();
    slow(PERSON);
    await flushPromises();
    expect(w.get('h1').text()).toBe('Robert De Niro');
    expect(w.get('.bio').text()).toBe('Another actor.');
    expect(calls.filter(c => c.path.startsWith('/library/people/p1/details'))).toHaveLength(0);
  });
});
