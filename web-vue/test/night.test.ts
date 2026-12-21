// Movie night (views/NightView.vue): starting one with its choices, a guest joining with a name only and
// swiping (buttons and arrow keys), the match with "Play" for the host, and the most liked without a match.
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
    calls = fakeServer({ 'POST /api/night': night({ key: 'hostkey', me: { name: 'Anna', votes: {} } }) });
    const replace = vi.spyOn(router, 'replace').mockResolvedValue(undefined);
    const w = mount(NightView, { global });
    await w.get('input[type=number]').setValue('120');
    await button(w, 'Start the movie night').trigger('click');
    await flushPromises();
    expect(calls[0].body).toEqual({ unwatched: true, genre: '', count: 20, max_minutes: 120 });
    expect(replace).toHaveBeenCalledWith('/night/K7Q2MX');
    expect(localStorage.getItem('night:K7Q2MX')).toBe('hostkey');
    // On the night's page: the QR code and link for the others.
    calls = fakeServer({ 'GET /api/night/K7Q2MX': night({ me: { name: 'Anna', votes: {} } }) });
    const h = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(h.find('.night-qr svg').exists()).toBe(true);
    expect(h.get('.night-link').text()).toBe('http://nas/#/night/K7Q2MX');
    expect(calls[0].path).toBe('/api/night/K7Q2MX?key=hostkey');
    h.unmount();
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
  });

  it('a night that is over says so', async () => {
    fakeServer({ 'GET /api/night/K7Q2MX': new Response(JSON.stringify({ error: 'This movie night is over' }), { status: 404, headers: { 'content-type': 'application/json' } }) });
    const w = mount(NightView, { global, props: { code: 'K7Q2MX' } });
    await flushPromises();
    expect(w.text()).toContain('This movie night is over');
    w.unmount();
  });
});
