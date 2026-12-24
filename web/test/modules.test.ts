// The small modules: a list loaded a page at a time (paged.ts), watching together (together.ts), the left
// menu's order (nav.ts), the poster size (cardSize.ts), the toast (toast.ts).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { defineComponent, h, withDirectives } from 'vue';
import { mount } from '@vue/test-utils';
import { session, type Item, type Me } from '../src/api';
import { setLang } from '../src/i18n';
import { usePaged } from '../src/paged';
import { checkInvites, declineInvite, invites, joinRoom, tg, tgLeave, tgSend } from '../src/together';
import { navList, setPinned } from '../src/nav';
import { cardSize, setCardSize } from '../src/cardSize';
import { toast, toastRun, toastState } from '../src/toast';
import { fakeServer, settle, type Call } from './server';

beforeEach(() => { setLang('en'); localStorage.clear(); });
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

/** usePaged inside a component (it needs one for its end). */
function paged(size: number, error = vi.fn(), first = vi.fn()) {
  let p!: ReturnType<typeof usePaged>;
  const w = mount(defineComponent({ setup() { p = usePaged({ url: s => `/list?start=${s}&size=${size}`, size, error, first }); return () => h('div'); } }));
  return { p, w, error, first };
}
const page = (start: number, n: number, total: number) => ({ MediaContainer: { totalSize: total, Metadata: Array.from({ length: n }, (_, i) => ({ id: start + i, title: 'T' + (start + i) })) } });

describe('a list loaded a page at a time', () => {
  it('has every place from the first page on, and fills a page when asked', async () => {
    const calls = fakeServer({
      'GET /list?start=0&size=2': page(0, 2, 5),
      'GET /list?start=4&size=2': page(4, 1, 5),
    });
    const { p, first } = paged(2);
    await p.loadPage(0);
    expect(p.total.value).toBe(5);
    expect(first).toHaveBeenCalledOnce();
    expect(p.items.value.map(x => x?.id ?? null)).toEqual([0, 1, null, null, null]);
    await p.loadPage(2);
    expect(p.items.value.map(x => x?.id ?? null)).toEqual([0, 1, null, null, 4]);
    // A page in is not asked for again.
    await p.loadPage(0);
    expect(calls.filter(c => c.path.includes('start=0'))).toHaveLength(1);
  });

  it('an answer for the list as it was before a reset is dropped', async () => {
    let answer!: (v: unknown) => void;
    fakeServer({ 'GET /list?start=0&size=2': () => new Promise(r => { answer = r; }) });
    const { p, first } = paged(2);
    const late = p.loadPage(0);
    await settle();
    p.reset();
    expect(p.generation()).toBe(1);
    answer(page(0, 2, 9));
    await late;
    expect(p.total.value).toBeNull();
    expect(p.items.value).toEqual([]);
    expect(first).not.toHaveBeenCalled();
  });

  it('an error is said, and the page can be asked for again', async () => {
    const calls = fakeServer({});
    const { p, error } = paged(2);
    await p.loadPage(0);
    expect(error).toHaveBeenCalledWith(expect.stringMatching(/not found/i));
    await p.loadPage(0);
    expect(calls).toHaveLength(2);
  });

  it('a title gone: the places move up, and the page with a gap loads again', async () => {
    const calls = fakeServer({
      'GET /list?start=0&size=2': page(0, 2, 4),
      'GET /list?start=2&size=2': page(2, 2, 4),
    });
    const { p } = paged(2);
    await p.loadPage(0);
    await p.loadPage(1);
    p.removeAt(1);
    expect(p.total.value).toBe(3);
    expect(p.items.value.map(x => x?.id)).toEqual([0, 2, 3]);
    p.removeAt(9);
    p.removeAt(-1);
    expect(p.items.value).toHaveLength(3);
    // Page 0 is whole again ([0, 2]); page 1 ([3]) is as long as it can be.
    await p.loadPage(0);
    await p.loadPage(1);
    expect(calls).toHaveLength(2);
    // One that leaves an empty place in its page (not loaded yet) is loaded again.
    p.items.value.splice(1, 0, null as unknown as Item);
    p.removeAt(0);
    await p.loadPage(0);
    expect(calls).toHaveLength(3);
  });

  it('an empty place near the screen loads its page; one only passed (the scroll bar dragged) or gone does not', async () => {
    vi.useFakeTimers();
    let seen: (es: { target: Element, isIntersecting: boolean }[]) => void = () => {};
    const watched = new Set<Element>();
    const disconnect = vi.fn();
    vi.stubGlobal('IntersectionObserver', class {
      constructor(cb: typeof seen) { seen = cb; }
      observe(el: Element) { watched.add(el); }
      unobserve(el: Element) { watched.delete(el); }
      disconnect = disconnect;
    });
    const calls = fakeServer({ 'GET /list': (c: Call) => { const start = Number(new URL(c.path, 'http://x').searchParams.get('start')); return page(start, 2, 8); } });
    let p!: ReturnType<typeof usePaged>;
    const places = [0, 2, 4, 6];
    const w = mount(defineComponent({ setup() {
      p = usePaged({ url: s => `/list?start=${s}&size=2`, size: 2, error: vi.fn() });
      return () => h('div', places.map(i => withDirectives(h('i', { 'data-i': i }), [[p.vPending]])));
    } }), { attachTo: document.body });
    const el = (i: number) => w.find(`[data-i="${i}"]`).element;
    expect(watched.size).toBe(4);
    // Near: loaded once it stays near for a moment.
    seen([{ target: el(2), isIntersecting: true }]);
    await vi.advanceTimersByTimeAsync(200);
    // Only passed: near, then away again before the moment is up.
    seen([{ target: el(4), isIntersecting: true }]);
    seen([{ target: el(4), isIntersecting: false }]);
    await vi.advanceTimersByTimeAsync(200);
    // Near, but no longer on the page by then.
    seen([{ target: el(6), isIntersecting: true }]);
    el(6).remove();
    await vi.advanceTimersByTimeAsync(200);
    expect(calls.map(c => c.path)).toEqual(['/list?start=2&size=2']);
    w.unmount();
    expect(disconnect).toHaveBeenCalled();
    expect(watched.size).toBe(0);
  });
});

describe('watching together', () => {
  afterEach(() => { tg.code = ''; tg.quiet = 0; invites.shown = null; });

  it("joins a room, keeps quiet for a moment, then sends this player's changes", async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(1_000_000);
    const calls = fakeServer({
      'GET /api/together/abc': { item: 7, position: 60000, paused: false, seq: 4, members: [{ id: 1, name: 'anna' }] },
      'POST /api/together/abc': { seq: 9 },
      'DELETE /api/together/abc': {},
    });
    const st = await joinRoom('abc');
    expect(st.item).toBe(7);
    expect([tg.code, tg.seq, tg.members.length]).toEqual(['abc', 4, 1]);
    // Following the room's own start is not sent back.
    tgSend(60, false);
    expect(calls.filter(c => c.method === 'POST')).toHaveLength(0);
    vi.setSystemTime(1_000_000 + 3001);
    tgSend(61.2345, true, { item: 8 });
    await settle();
    expect(calls.at(-1)).toEqual({ method: 'POST', path: '/api/together/abc', body: { position: 61235, paused: true, item: 8 } });
    expect(tg.seq).toBe(9);
    tgLeave();
    await settle();
    expect(calls.at(-1)?.method).toBe('DELETE');
    expect(tg.code).toBe('');
    // Out of the room nothing is sent.
    tgSend(1, false);
    expect(calls.at(-1)?.method).toBe('DELETE');
  });

  it('an invitation is shown once; declined, the server hears of it', async () => {
    const inv = { code: 'r1', by: 'Lizzie', title: 'Heat', members: ['Lizzie'] };
    const calls = fakeServer({ 'GET /api/together/invites': { invites: [inv] }, 'DELETE /api/together/r1/invite': {} });
    await checkInvites();
    expect(invites.shown).toEqual(inv);
    declineInvite(inv);
    await settle();
    expect(calls.at(-1)).toMatchObject({ method: 'DELETE', path: '/api/together/r1/invite' });
    await checkInvites();
    expect(invites.shown).toBeNull();
    // Not asked at all while in a room.
    tg.code = 'x';
    const before = calls.length;
    await checkInvites();
    expect(calls).toHaveLength(before);
  });
});

describe("the left menu's order", () => {
  beforeEach(() => {
    session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }, { id: 3, key: '3', title: 'Fotos', type: 'photo' }];
    session.me = { id: 1, username: 'anna', admin: false } as Me;
  });
  afterEach(() => { session.me = null; session.sections = []; });

  it('in the order chosen; new ones after the placed ones, in the server order', () => {
    session.me!.sidebar = { order: ['stats', 's2'], hidden: ['s3'] };
    expect(navList.value.map(e => e.key)).toEqual(['stats', 's2', 's1', 's3', 'playlists']);
    expect(navList.value.find(e => e.key === 's3')).toMatchObject({ hidden: true, icon: 'photo', to: '/library/3' });
    expect(navList.value.find(e => e.key === 's2')?.icon).toBe('tv');
  });

  it('pinned again after the last pinned one, unpinned at the end; kept on the server', async () => {
    const calls: Call[] = fakeServer({ 'PUT /api/me/sidebar': {} });
    session.me!.sidebar = { order: ['s1', 's2', 's3', 'playlists', 'stats'], hidden: ['s3', 'stats'] };
    setPinned('stats', true);
    await settle();
    expect(calls.at(-1)?.body).toEqual({ order: ['s1', 's2', 's3', 'playlists', 'stats'], hidden: ['s3'] });
    expect(toastState.text).toBe('Pinned to the menu');
    setPinned('s1', false);
    await settle();
    expect(calls.at(-1)?.body).toEqual({ order: ['s2', 's3', 'playlists', 'stats', 's1'], hidden: ['s3', 's1'] });
    setPinned('nope', true);
    expect(calls).toHaveLength(2);
  });

  it('a menu that could not be kept is said', async () => {
    fakeServer({});
    setPinned('s1', false);
    await settle();
    expect(toastState.text).toMatch(/not found/i);
  });
});

describe('the poster size', () => {
  afterEach(() => { session.me = null; });

  it('within its bounds, kept in the browser and (a moment later, once) in the account', async () => {
    vi.useFakeTimers();
    const calls = fakeServer({ 'POST /api/me/prefs': {} });
    session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as Me;
    setCardSize(999);
    expect(cardSize.value).toBe(300);
    setCardSize(10);
    expect(cardSize.value).toBe(100);
    setCardSize(180.4);
    expect(cardSize.value).toBe(180);
    expect(localStorage.getItem('cardSize')).toBe('180');
    expect(session.me.prefs?.cardSize).toBe('180');
    expect(calls).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(600);
    expect(calls).toEqual([{ method: 'POST', path: '/api/me/prefs', body: { cardSize: '180' } }]);
  });
});

describe('the toast', () => {
  it('goes after its time; with a button it stays longer, and the button runs once', async () => {
    vi.useFakeTimers();
    toast('Gespeichert', 1000);
    expect(toastState.text).toBe('Gespeichert');
    vi.advanceTimersByTime(1001);
    expect(toastState.text).toBe('');
    const run = vi.fn();
    toast('Entfernt', 1000, { label: 'Undo', run });
    vi.advanceTimersByTime(5000);
    expect(toastState.text).toBe('Entfernt');
    toastRun();
    expect(run).toHaveBeenCalledOnce();
    expect(toastState.text).toBe('');
    toastRun();
    expect(run).toHaveBeenCalledOnce();
  });

  it("a button that fails says why", async () => {
    toast('Entfernt', 1000, { label: 'Undo', run: () => Promise.reject(new Error('Nope')) });
    toastRun();
    await settle();
    expect(toastState.text).toBe('Nope');
  });
});
