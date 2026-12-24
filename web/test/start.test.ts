// Opening the app with what the last visit ended with (start() in src/api.ts, home's rows in HomeView.vue), and a
// row's pictures loaded once it is near (src/near.ts).
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { defineComponent, h, ref } from 'vue';
import { loadWhenNear } from '../src/near';
import { fakeServer, json, settle, signedIn } from './server';

/** The app's api.ts as a page just opened has it. */
const opened = async () => { vi.resetModules(); return import('../src/api'); };
const never = () => new Promise(() => {});
const HUBS = { MediaContainer: { Hub: [{ hubIdentifier: 'watchlist', title: 'Watchlist', Metadata: [] }] } };

beforeEach(() => { localStorage.clear(); sessionStorage.clear(); localStorage.setItem('token', 'tok'); window.location.hash = '#/'; });
afterEach(() => vi.unstubAllGlobals());

describe('opening the app', () => {
  it('the first time as the server answers; then at once with what was kept, which the answers replace', async () => {
    fakeServer({ ...signedIn(), 'GET /hubs': HUBS });
    let a = await opened();
    await a.start();
    expect(a.session.me?.username).toBe('anna');
    a.keepHome({ hubs: [{ title: 'Kept' }] });

    // The server does not answer yet: everything is there already, and home's rows are asked for.
    let answer = (_: unknown) => {};
    const calls = fakeServer({ ...signedIn(), 'GET /api/me': () => new Promise(r => { answer = r; }), 'GET /hubs': HUBS });
    a = await opened();
    await a.start();
    expect(a.session.me?.username).toBe('anna');
    expect(a.session.sections.map(s => s.title)).toEqual(['Filme']);
    expect(a.pictureTicket.value).toBe('tk');
    expect(a.keptHome()).toEqual({ hubs: [{ title: 'Kept' }] });
    expect(await a.getAhead('/hubs')).toEqual(HUBS);
    expect(calls.filter(c => c.path === '/hubs')).toHaveLength(1);
    answer({ id: 1, username: 'berta', admin: false, prefs: {} });
    await settle();
    expect(a.session.me?.username).toBe('berta');
  });

  it('no longer signed in: what was kept is gone, and the sign-in is asked for', async () => {
    fakeServer(signedIn());
    let a = await opened();
    await a.start();
    fakeServer({ ...signedIn(), 'GET /api/me': () => json({ error: 'Please sign in' }, 401) });
    a = await opened();
    const out = vi.fn();
    a.setSignedOutHandler(out);
    await a.start();
    await settle();
    expect(out).toHaveBeenCalled();
    expect(a.session.me).toBe(null);
    expect(localStorage.getItem('start')).toBe(null);
  });

  it('another sign-in, or an old picture ticket: not with what was kept', async () => {
    fakeServer(signedIn());
    let a = await opened();
    await a.start();
    const kept = JSON.parse(localStorage.getItem('start')!);
    for (const s of [{ ...kept, token: 'someone else' }, { ...kept, ticket: { ticket: 'old', expires: 5 } }]) {
      localStorage.setItem('start', JSON.stringify(s));
      fakeServer({ ...signedIn(), 'GET /api/me': never });
      a = await opened();
      a.start();
      await settle();
      expect(a.session.me).toBe(null);
    }
  });

  it('a sign-in for this tab only: kept for this tab only', async () => {
    localStorage.setItem('autoLogin', '0'); localStorage.removeItem('token'); sessionStorage.setItem('token', 'tok');
    fakeServer(signedIn());
    await (await opened()).start();
    expect(localStorage.getItem('start')).toBe(null);
    expect(sessionStorage.getItem('start')).toContain('anna');
  });
});

describe('a row near the screen', () => {
  it('loads all its pictures, and is not looked for any longer', async () => {
    let seen = (_: { isIntersecting: boolean }[]) => {};
    const disconnect = vi.fn(), observe = vi.fn();
    vi.stubGlobal('IntersectionObserver', class { constructor(f: typeof seen) { seen = f; } observe = observe; disconnect = disconnect; });
    const w = mount(defineComponent({ setup() { const el = ref<HTMLElement | null>(null); loadWhenNear(el); return () => h('div', { class: 'lane' }, h('p', { ref: el }, [h('img', { loading: 'lazy' }), h('img', { loading: 'lazy' })])); } }));
    await flushPromises();
    const how = () => w.findAll('img').map(i => i.attributes('loading'));
    expect(observe).toHaveBeenCalledWith(w.element);
    seen([{ isIntersecting: false }]);
    expect(how()).toEqual(['lazy', 'lazy']);
    seen([{ isIntersecting: true }]);
    expect(how()).toEqual(['eager', 'eager']);
    expect(disconnect).toHaveBeenCalled();
  });
});
