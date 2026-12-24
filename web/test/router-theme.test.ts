// Theme music on an item's page (src/theme.ts) and what the router does beyond its guards (src/router.ts): the
// last page taken up again on opening, and a page loaded again when a part of the app is gone (a new version).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fakeServer, settle } from './server';

type Fn = () => void;
let made: FakeAudio[];
class FakeAudio {
  volume = 1; loop = false; muted = false; paused = true; src: string | null;
  on: Record<string, Fn[]> = {};
  play = vi.fn(async () => { this.paused = false; });
  constructor(src: string) { this.src = src; made.push(this); }
  pause() { this.paused = true; }
  removeAttribute(a: string) { if (a === 'src') this.src = null; }
  addEventListener(t: string, f: Fn) { (this.on[t] ??= []).push(f); }
  fire(t: string) { this.on[t]?.forEach(f => f()); }
}

/** A fresh theme.ts with its own api (the ticket cache and the page it plays for are its own). */
async function fresh(prefs: Record<string, string> = {}) {
  vi.resetModules();
  const api = await import('../src/api');
  api.session.me = { id: 1, username: 'anna', admin: false, prefs } as never;
  const pip = await import('../src/pip');
  return { ...(await import('../src/theme')), pip };
}
const TICKET = { 'GET /api/ticket': { ticket: 'tk', expires: Date.now() / 1000 + 3600 } };

beforeEach(() => { made = []; vi.stubGlobal('Audio', FakeAudio); localStorage.clear(); });
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

describe('theme music', () => {
  it('quiet, with its ticket, looped as chosen; once per page; not when switched off or while a video plays small', async () => {
    fakeServer(TICKET);
    let m = await fresh({ themeLoop: '0' });
    await m.startTheme('7');
    await m.startTheme('7');
    expect(made).toHaveLength(1);
    expect(made[0]).toMatchObject({ volume: 0.5, loop: false, muted: false });
    expect(made[0].src).toContain('/library/metadata/7/theme');
    expect(made[0].src).toContain('tk');
    expect(m.theme.playing).toBe(false);
    made[0].fire('playing');
    expect(m.theme.playing).toBe(true);
    made[0].fire('ended');
    expect(m.theme.playing).toBe(false);

    m = await fresh({ themeMusic: '0' });
    await m.startTheme('7');
    m = await fresh();
    m.pip.playing.id = '9';
    await m.startTheme('7');
    expect(made).toHaveLength(1);
  });

  it('no ticket: nothing, and the page may try again; a page left before its ticket came: its music not started', async () => {
    let ok = false;
    fakeServer({ 'GET /api/ticket': () => (ok ? TICKET['GET /api/ticket'] : new Response('', { status: 500 })) });
    const m = await fresh();
    await m.startTheme('7');
    expect(made).toHaveLength(0);
    ok = true;
    await m.startTheme('7');
    expect(made).toHaveLength(1);

    const m2 = await fresh();
    const p = m2.startTheme('8');
    m2.stopTheme();
    await p;
    expect(made).toHaveLength(1);
  });

  it('the browser wants a click first: the first click or key starts it, once; another refusal is left alone', async () => {
    fakeServer(TICKET);
    vi.stubGlobal('Audio', class extends FakeAudio {
      play = vi.fn(() => (this.play.mock.calls.length === 1 ? Promise.reject(Object.assign(new Error('no'), { name: 'NotAllowedError' })) : Promise.resolve()));
    });
    const m = await fresh();
    await m.startTheme('7');
    await settle();
    const a = made[0];
    expect(a.play).toHaveBeenCalledTimes(1);
    document.dispatchEvent(new KeyboardEvent('keydown'));
    document.dispatchEvent(new Event('pointerdown'));
    expect(a.play).toHaveBeenCalledTimes(2);

    vi.stubGlobal('Audio', class extends FakeAudio { play = vi.fn(() => Promise.reject(new Error('gone'))); });
    const m2 = await fresh();
    await m2.startTheme('8');
    await settle();
    document.dispatchEvent(new Event('pointerdown'));
    expect(made[1].play).toHaveBeenCalledTimes(1);
  });

  it('a broken file: not playing; leaving the page fades it out over two seconds', async () => {
    fakeServer(TICKET);
    const m = await fresh();
    await m.startTheme('7');
    made[0].fire('playing');
    made[0].fire('error');
    expect(m.theme.playing).toBe(false);

    await m.startTheme('8');
    const a = made[1];
    a.fire('playing');
    vi.useFakeTimers();
    m.stopTheme();
    expect(m.theme.playing).toBe(false);
    vi.advanceTimersByTime(1000);
    expect(a.volume).toBeGreaterThan(0.2);
    expect(a.volume).toBeLessThan(0.3);
    expect(a.paused).toBe(false);
    vi.advanceTimersByTime(1100);
    expect(a.paused).toBe(true);
    expect(a.src).toBeNull();
    // (Its late events no longer count.)
    a.fire('playing');
    expect(m.theme.playing).toBe(false);
  });

  it('the mute button: kept in this browser, the music now and the next one muted', async () => {
    fakeServer(TICKET);
    const m = await fresh();
    await m.startTheme('7');
    m.toggleThemeMute();
    expect(made[0].muted).toBe(true);
    expect(localStorage.getItem('themeMuted')).toBe('1');
    const m2 = await fresh();
    expect(m2.theme.muted).toBe(true);
    await m2.startTheme('8');
    expect(made[1].muted).toBe(true);
    m2.toggleThemeMute();
    expect(localStorage.getItem('themeMuted')).toBe('0');
  });
});

describe('the router', () => {
  /** A fresh router (it takes up the last page only on its first way). */
  async function freshRouter(prefs: Record<string, string>) {
    vi.resetModules();
    const api = await import('../src/api');
    api.session.me = { id: 1, username: 'anna', admin: false, prefs } as never;
    return (await import('../src/router')).router;
  }
  beforeEach(() => { location.hash = ''; });

  it('"Remember the last page": opened without an address, the page left; not the player or a room, and only first', async () => {
    localStorage.setItem('vue-lastPage', '/stats');
    let r = await freshRouter({ rememberTab: '1' });
    await r.push('/');
    expect(r.currentRoute.value.fullPath).toBe('/stats');
    await r.push('/');
    expect(r.currentRoute.value.fullPath).toBe('/');

    for (const last of ['/play/7', '/together/ab12']) {
      localStorage.setItem('vue-lastPage', last);
      r = await freshRouter({ rememberTab: '1' });
      await r.push('/');
      expect(r.currentRoute.value.fullPath).toBe('/');
    }
    localStorage.setItem('vue-lastPage', '/stats');
    r = await freshRouter({});
    await r.push('/');
    expect(r.currentRoute.value.fullPath).toBe('/');
  });

  it('a part of the app gone (a new version): the page loaded again where it was going, once a minute at most', async () => {
    const r = await freshRouter({});
    sessionStorage.clear();
    const reload = vi.spyOn(location, 'reload').mockImplementation(() => {});
    const gone = () => Promise.reject(new TypeError('Failed to fetch dynamically imported module: /assets/Stats-1.js'));
    r.addRoute({ path: '/gone', component: gone });
    r.addRoute({ path: '/broken', component: () => Promise.reject(new Error('something else')) });
    await r.push('/broken').catch(() => {});
    expect(reload).not.toHaveBeenCalled();
    await r.push('/gone').catch(() => {});
    expect(reload).toHaveBeenCalledTimes(1);
    expect(window.location.hash).toBe('#/gone');
    await r.push('/gone').catch(() => {});
    expect(reload).toHaveBeenCalledTimes(1);
  });
});
