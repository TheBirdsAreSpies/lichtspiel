// Movie night (views/NightView.vue): starting one with its choices (movies, shows or both, a genre from the list,
// a length from the quick choices or typed), a guest joining with a name only and swiping (buttons and arrow
// keys, back and skip), the QR code folding away once someone joined, the match with "Play" for the host (a
// show opens on its page), and the most liked without a match.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import NightView from '../src/views/NightView.vue';
import { fakeServer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const film = (id: string, title: string) => ({ id, title, year: 1995, summary: 'Worum es geht', duration: 6000000, genres: ['Crime'], poster: `/api/night/K7Q2MX/poster/${id}` });
const FILMS = [film('10', 'Heat'), film('11', 'Alien')];
const night = (o: Record<string, unknown> = {}) => ({ code: 'K7Q2MX', link: 'http://nas/#/night/K7Q2MX', qr: '<svg></svg>', host: 'Anna',
  people: [{ name: 'Anna', voted: 0, done: false }], films: FILMS, matched: null, done: false, top: [], me: null, ...o });

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  session.me = null;
  session.sections = [];
});
afterEach(() => { vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('movie night', () => {
  it('is started with its choices; the host sees the way in for the others', async () => {
    session.me = { id: 1, username: 'anna', admin: false, movie_night: true, prefs: {} } as never;
    calls = fakeServer({
      'POST /api/night': night({ key: 'hostkey', me: { name: 'Anna', votes: {} } }),
      'GET /api/night': (c: Call) => ({ count: c.path.includes('kind=show') ? 4 : 30, genres: [{ name: 'Crime', count: 12 }, { name: 'Drama', count: 9 }] }),
    });
    const replace = vi.spyOn(router, 'replace').mockResolvedValue(undefined);
    const w = mount(NightView, { global });
    await flushPromises();
    expect(calls[0].path).toBe('/api/night?kind=movie&unwatched=1');
    expect(w.text()).toContain('30 titles to choose from');
    // The genres there are, to pick from.
    expect(w.findAll('select')[0].findAll('option').map(o => o.text())).toEqual(['any', 'Crime (12)', 'Drama (9)']);
    await w.findAll('select')[0].setValue('Drama');
    // Shows: the choices are asked again.
    await button(w, 'Shows').trigger('click');
    await flushPromises();
    expect(calls.at(-1)!.path).toBe('/api/night?kind=show&unwatched=1');
    expect(w.text()).toContain('4 titles to choose from');
    // Children on the couch: an age rating at most.
    await button(w, '12').trigger('click');
    await flushPromises();
    expect(calls.at(-1)!.path).toBe('/api/night?kind=show&unwatched=1&max_age=12');
    // When it was released: a decade, then one end of it typed (not asked before the year is whole).
    await button(w, '1990s').trigger('click');
    await flushPromises();
    expect(calls.at(-1)!.path).toBe('/api/night?kind=show&unwatched=1&max_age=12&year_from=1990&year_to=1999');
    const before = calls.length;
    await w.get('[aria-label="To year"]').setValue('20');
    await flushPromises();
    await w.get('[aria-label="To year"]').setValue('2005');
    await flushPromises();
    expect(calls.slice(before).at(-1)!.path).toContain('year_from=1990&year_to=2005');
    expect(calls.slice(before).some(c => c.path.endsWith('year_to=20'))).toBe(false);
    expect(button(w, '1990s').classes()).not.toContain('on');
    // A length from the quick choices, then one typed.
    await button(w, '90').trigger('click');
    expect((w.get('input[type=number]').element as HTMLInputElement).value).toBe('90');
    expect(button(w, '90').classes()).toContain('on');
    await w.get('input[type=number]').setValue('130');
    expect(button(w, 'any').classes()).not.toContain('on');
    await button(w, 'Start the movie night').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')!.body).toEqual({ kind: 'show', unwatched: true, genre: 'Drama', count: 20, max_age: 12, year_from: 1990, year_to: 2005, max_minutes: 130 });
    expect(replace).toHaveBeenCalledWith('/night/K7Q2MX');
    expect(localStorage.getItem('night:K7Q2MX')).toBe('hostkey');
    // On the night's page: the QR code and link for the others.
    calls = fakeServer({ 'GET /api/night/K7Q2MX': night({ me: { name: 'Anna', votes: {} } }) });
    const h = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(h.find('.night-qr svg').exists()).toBe(true);
    expect(h.get('.night-link').text()).toBe('http://nas/#/night/K7Q2MX');
    expect(calls[0].path).toBe('/api/night/K7Q2MX?key=hostkey');
    // Once someone joined, it folds away; it opens again by hand.
    calls = fakeServer({ 'GET /api/night/K7Q2MX': night({ me: { name: 'Anna', votes: {} }, people: [{ name: 'Anna', voted: 0, done: false }, { name: 'Oma', voted: 0, done: false, away: true }] }) });
    const g = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(g.find('.night-qr').exists()).toBe(false);
    expect(g.get('.pill.away').text()).toBe('Oma · away');
    await button(g, 'Invite others').trigger('click');
    expect(g.find('.night-qr').exists()).toBe(true);
    await button(g, 'Fold away').trigger('click');
    expect(g.find('.night-qr').exists()).toBe(false);
    h.unmount();
    g.unmount();
  });

  it('the QR code folds away after the first card; opened again by hand it stays', async () => {
    session.me = { id: 1, username: 'anna', admin: false, movie_night: true, prefs: {} } as never;
    localStorage.setItem('night:K7Q2MX', 'hostkey');
    localStorage.setItem('night:K7Q2MX:host', '1');
    fakeServer({ 'GET /api/night/K7Q2MX': night({ films: [...FILMS, film('12', 'Up')], me: { name: 'Anna', votes: {} } }) });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.find('.night-qr').exists()).toBe(true);
    await w.get('[aria-label=Skip]').trigger('click');
    expect(w.find('.night-qr').exists()).toBe(false);
    await button(w, 'Invite others').trigger('click');
    await w.get('[aria-label=Skip]').trigger('click');
    expect(w.find('.night-qr').exists()).toBe(true);
    w.unmount();
  });

  it('a thumb can be taken back and a title skipped for later', async () => {
    const F3 = [...FILMS, film('12', 'Up')];
    let votes: Record<string, boolean> = {};
    localStorage.setItem('night:K7Q2MX', 'guestkey');
    calls = fakeServer({
      'GET /api/night/K7Q2MX': () => night({ films: F3, me: { name: 'Oma', votes } }),
      'POST /api/night/K7Q2MX/vote': (c: Call) => {
        const b = c.body as { id: string, like?: boolean, undo?: boolean };
        votes = { ...votes };
        if (b.undo) delete votes[b.id]; else votes[b.id] = !!b.like;
        return night({ films: F3, me: { name: 'Oma', votes } });
      },
    });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    const title = () => w.get('.night-card h2').text();
    expect(title()).toContain('Heat');
    expect(w.get('[aria-label=Back]').attributes('disabled')).toBeDefined();
    await w.get('[aria-label=Skip]').trigger('click');
    expect(title()).toContain('Alien');
    await w.get('.night-yes').trigger('click');
    await flushPromises();
    expect(title()).toContain('Up');
    // Back: Alien again, its thumb taken back.
    await w.get('[aria-label=Back]').trigger('click');
    await flushPromises();
    expect(title()).toContain('Alien');
    expect(calls.at(-1)!.body).toEqual({ key: 'guestkey', id: '11', undo: true });
    await w.get('.night-no').trigger('click');
    await flushPromises();
    await w.get('.night-no').trigger('click'); // Up
    await flushPromises();
    // The skipped one comes last.
    expect(title()).toContain('Heat');
    w.unmount();
  });

  it('"More" unfolds the whole plot and the cast, and stays open for the next title', async () => {
    localStorage.setItem('night:K7Q2MX', 'guestkey');
    const heat = { ...FILMS[0], tagline: 'A Los Angeles crime saga', directors: ['Michael Mann'], cast: [{ name: 'Al Pacino', role: 'Vincent Hanna' }] };
    fakeServer({ 'GET /api/night/K7Q2MX': night({ films: [heat, FILMS[1]], me: { name: 'Oma', votes: {} } }) });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.find('.night-details').exists()).toBe(false);
    await w.get('.night-more').trigger('click');
    for (const text of ['A Los Angeles crime saga', 'Worum es geht', 'Directed by Michael Mann', 'Al Pacino · Vincent Hanna']) expect(w.get('.night-details').text()).toContain(text);
    await w.get('[aria-label=Skip]').trigger('click');
    expect(w.get('.night-details').text()).not.toContain('Al Pacino');
    await button(w, 'Less').trigger('click');
    expect(w.find('.night-details').exists()).toBe(false);
    w.unmount();
  });

  it('a guest joins with a name only and swipes; the match says so', async () => {
    let votes: Record<string, boolean> = {};
    calls = fakeServer({
      'GET /api/night/K7Q2MX': () => night(),
      'POST /api/night/K7Q2MX/join': night({ key: 'guestkey', me: { name: 'Oma', votes: {} } }),
      'POST /api/night/K7Q2MX/vote': (c: Call) => {
        const b = c.body as { id: string, like: boolean };
        votes = { ...votes, [b.id]: b.like };
        return night({ me: { name: 'Oma', votes }, matched: b.like ? FILMS[1] : null });
      },
    });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.text()).toContain('Anna invites you to choose a movie together.');
    await w.get('.night-join input').setValue('Oma');
    await w.get('.night-join').trigger('submit');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')!.body).toEqual({ name: 'Oma' });
    expect(localStorage.getItem('night:K7Q2MX')).toBe('guestkey');
    expect(w.get('.night-card h2').text()).toContain('Heat');
    await w.get('.night-no').trigger('click');
    await flushPromises();
    expect(w.get('.night-card h2').text()).toContain('Alien');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }));
    await flushPromises();
    expect(calls.filter(c => c.path.endsWith('/vote')).map(c => c.body)).toEqual([{ key: 'guestkey', id: '10', like: false }, { key: 'guestkey', id: '11', like: true }]);
    expect(w.get('.night-match h2').text()).toBe('It’s a match!');
    expect(w.text()).toContain('Everyone likes it. Enjoy the movie!');
    expect(w.findAll('button').some(b => b.text() === '▶ Play')).toBe(false); // only the host plays it
    w.unmount();
  });

  it('the host plays the match; without one the most liked are shown', async () => {
    session.me = { id: 1, username: 'anna', admin: false, movie_night: true, prefs: {} } as never;
    localStorage.setItem('night:K7Q2MX', 'hostkey');
    localStorage.setItem('night:K7Q2MX:host', '1');
    fakeServer({ 'GET /api/night/K7Q2MX': night({ me: { name: 'Anna', votes: { 10: true, 11: true } }, done: true, top: [{ ...FILMS[0], likes: 2 }] }) });
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.text()).toContain('No movie everyone likes');
    expect(w.get('.night-topfilm').text()).toContain('Heat');
    await button(w, '▶ Play').trigger('click');
    expect(push).toHaveBeenCalledWith({ name: 'play', params: { id: '10' } });
    w.unmount();
    // A show opens on its page.
    fakeServer({ 'GET /api/night/K7Q2MX': night({ me: { name: 'Anna', votes: {} }, matched: { ...FILMS[0], type: 'show', episodes: 8 } }) });
    const s = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    await button(s, 'Open the show').trigger('click');
    expect(push).toHaveBeenLastCalledWith({ name: 'item', params: { id: '10' } });
    s.unmount();
  });

  it('a night that is over says so', async () => {
    fakeServer({ 'GET /api/night/K7Q2MX': new Response(JSON.stringify({ error: 'This movie night is over' }), { status: 404, headers: { 'content-type': 'application/json' } }) });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.text()).toContain('This movie night is over');
    w.unmount();
  });
});
