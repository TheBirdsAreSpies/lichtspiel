// The small helpers around the pages: a box over the page (components/Modal.vue), the search through the server's
// settings (serverSettings.ts), the place on a page gone back to (scroll.ts), posters coming in (motion.ts), a
// page in its picture's colours (tint.ts) and the codecs sent along (codecs.ts).
import { mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { defineComponent, h, ref } from 'vue';
import type { Router } from 'vue-router';
import { session } from '../src/api';
import { setLang, t } from '../src/i18n';
import Modal from '../src/components/Modal.vue';
import { serverMatches } from '../src/serverSettings';

const key = (k: string) => document.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML = ''; });

describe('a box over the page', () => {
  it('Escape closes only the top one; then the one below', async () => {
    const one = vi.fn(), two = vi.fn(), top = ref(true);
    const w = mount(defineComponent(() => () => [h(Modal, { title: 'One', onClose: one }), top.value ? h(Modal, { title: 'Two', onClose: two }) : null]), { attachTo: document.body });
    key('Escape');
    expect(two).toHaveBeenCalledTimes(1);
    expect(one).not.toHaveBeenCalled();
    top.value = false;
    await w.vm.$nextTick();
    key('Escape');
    expect(one).toHaveBeenCalledTimes(1);
    key('Enter');
    expect(one).toHaveBeenCalledTimes(1);
  });

  it('the first field to type in gets the focus, not a checkbox; without one the box', async () => {
    let w = mount(Modal, { props: { title: 'Edit' }, slots: { default: '<input type="checkbox" id="c"><select id="s"></select>' }, attachTo: document.body });
    expect(document.activeElement?.id).toBe('s');
    w.unmount();
    w = mount(Modal, { props: { title: 'Ask' }, slots: { default: '<p>Sure?</p>' }, attachTo: document.body });
    expect(document.activeElement?.classList.contains('modal')).toBe(true);
    expect(document.querySelector('.modal')?.getAttribute('aria-label')).toBe('Ask');
  });

  it('a click beside it and the ✕ close it, a click inside does not; its buttons at the bottom', async () => {
    const close = vi.fn();
    mount(Modal, { props: { title: 'Edit', onClose: close }, slots: { actions: '<button id="ok">OK</button>' }, attachTo: document.body });
    expect(document.querySelector('.actions #ok')).not.toBeNull();
    document.querySelector('.modal')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    expect(close).not.toHaveBeenCalled();
    document.querySelector('.modal-back')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    (document.querySelector('.modal-x') as HTMLElement).click();
    expect(close).toHaveBeenCalledTimes(2);
  });
});

describe("the search through the server's settings", () => {
  it('nothing for nothing; per tab how many rows have it in their name, help or choices; in the language shown', () => {
    expect(serverMatches('  ', t)).toEqual([]);
    expect(serverMatches('make my cpu hurt', t)).toEqual([['transcoder', 'Transcoder', 1]]);
    // Its heading and two fields named so.
    expect(serverMatches('Transcode helper', t).find(m => m[0] === 'transcoder')?.[2]).toBe(3);
    expect(serverMatches('zzqx', t)).toEqual([]);
    setLang('de');
    expect(serverMatches('meine cpu darf leiden', t)).toEqual([['transcoder', 'Transcoder', 1]]);
    expect(serverMatches('make my cpu hurt', t)).toEqual([]);
  });
});

/** A router as far as these helpers use it: its hooks, called by the test. */
function fakeRouter() {
  const before: (() => void)[] = [], after: ((to: unknown, from: unknown, failure?: unknown) => void)[] = [];
  const r = { beforeEach: (f: () => void) => before.push(f), afterEach: (f: (typeof after)[0]) => after.push(f) } as unknown as Router;
  return { r, leave: () => before.forEach(f => f()), arrive: (to = { path: '/b', query: {} }, from = { path: '/a', query: {} }, failure?: unknown) => after.forEach(f => f(to, from, failure)) };
}

describe('the place on a page gone back to', () => {
  let observed: (() => void)[];
  beforeEach(() => {
    observed = [];
    vi.stubGlobal('ResizeObserver', class { constructor(f: () => void) { observed.push(f); } observe() {} disconnect = vi.fn(); });
  });

  it('a new page from the top; going back to the place left, its rows sideways too, until one does something', async () => {
    vi.resetModules();
    const { scrollBehavior, useScroll } = await import('../src/scroll');
    const { r, leave, arrive } = fakeRouter();
    useScroll(r);
    document.body.innerHTML = '<div class="main"><div class="row"><h2>Movies</h2><div class="strip"></div></div></div>';
    const strip = document.querySelector<HTMLElement>('.strip')!;
    history.replaceState({ position: 3 }, '');
    arrive();
    strip.scrollLeft = 240;
    leave();
    expect(scrollBehavior({} as never, {} as never, null)).toEqual({ top: 0 });

    // Back on page 3: a fresh strip (the page drawn anew).
    document.body.innerHTML = '<div class="main"><div class="row"><h2>Movies</h2><div class="strip"></div></div></div>';
    const again = document.querySelector<HTMLElement>('.strip')!;
    const sideways = vi.spyOn(again, 'scrollTo');
    const down = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
    expect(scrollBehavior({} as never, {} as never, { left: 0, top: 800 })).toBe(false);
    expect(sideways).toHaveBeenCalledWith({ left: 240, behavior: 'instant' });
    expect(down).toHaveBeenCalledWith({ top: 800, behavior: 'instant' });
    // The page grows: gone to again; a key pressed: left alone.
    observed.at(-1)!();
    expect(down).toHaveBeenCalledTimes(2);
    key('ArrowDown');
    const n = down.mock.calls.length;
    window.dispatchEvent(new WheelEvent('wheel', { deltaY: 50 }));
    expect(scrollBehavior({} as never, {} as never, null)).toEqual({ top: 0 });
    expect(down.mock.calls.length).toBe(n);
  });

  it('a swipe sideways (going back on a touchpad) does not stop it; a scroll down does; and after 15 s it gives up', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    vi.resetModules();
    const { scrollBehavior } = await import('../src/scroll');
    const down = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
    scrollBehavior({} as never, {} as never, { left: 0, top: 800 });
    const grow = observed.at(-1)!;
    window.dispatchEvent(new WheelEvent('wheel', { deltaX: 80, deltaY: 5 }));
    grow();
    expect(down).toHaveBeenCalledTimes(2);
    window.dispatchEvent(new WheelEvent('wheel', { deltaY: 80 }));
    scrollBehavior({} as never, {} as never, { left: 0, top: 800 });
    const grow2 = observed.at(-1)!;
    vi.advanceTimersByTime(15000);
    const n = down.mock.calls.length;
    grow2();
    // (The observer is let go of; a late call would go nowhere in a browser.)
    expect(n).toBe(3);
  });
});

describe('posters coming in', () => {
  let animate: ReturnType<typeof vi.fn>;
  const cards = (n: number, inView = n) => {
    document.body.innerHTML = '<div class="main"><div class="box"></div></div>';
    const box = document.querySelector('.box')!;
    for (let i = 0; i < n; i++) {
      const c = document.createElement('div');
      c.className = 'card';
      c.getBoundingClientRect = () => ({ width: 100, top: i < inView ? 10 : 5000, bottom: i < inView ? 160 : 5150, left: 10, right: 110 }) as DOMRect;
      box.append(c);
    }
    return box;
  };
  const delays = () => animate.mock.calls.map(c => (c[1] as KeyframeAnimationOptions).delay);
  /** A fresh motion.ts (it keeps what it did), and the prefs it reads. */
  async function fresh() {
    vi.resetModules();
    const api = await import('../src/api');
    const prefs: Record<string, string> = {};
    api.session.me = { id: 1, username: 'anna', admin: true, prefs } as never;
    return { ...(await import('../src/motion')), prefs };
  }
  beforeEach(() => {
    animate = vi.fn();
    Element.prototype.animate = animate as never;
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
  });

  it('the cards in view one after the other, each only once; the length chosen in the settings, kept within bounds', async () => {
    const { cardsIn, motionMs, prefs } = await fresh();
    const box = cards(4, 3);
    cardsIn(box);
    expect(delays()).toEqual([0, 28, 56]);
    expect((animate.mock.calls[0][1] as KeyframeAnimationOptions).duration).toBe(320);
    cardsIn(box);
    expect(animate).toHaveBeenCalledTimes(3);
    prefs.motionMs = '640';
    expect(motionMs()).toBe(640);
    cardsIn(cards(2));
    expect(delays().slice(3)).toEqual([0, 56]);
    prefs.motionMs = '50000';
    expect(motionMs()).toBe(1000);
    prefs.motionMs = 'x';
    expect(motionMs()).toBe(320);
  });

  it('many cards: the last one still within the time; animations off or less motion asked for: none', async () => {
    const { cardsIn, prefs } = await fresh();
    cardsIn(cards(90));
    expect(Math.max(...delays() as number[])).toBeLessThan(900);
    animate.mockClear();
    prefs.motion = '0';
    cardsIn(cards(3));
    prefs.motion = '1';
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    cardsIn(cards(3));
    expect(animate).not.toHaveBeenCalled();
  });

  it('a page opened: its cards as they are put in; going back (also within the time the page before is watched) or the same page: none', async () => {
    const { cardsIn, useStagger } = await fresh();
    const { r, arrive } = fakeRouter();
    useStagger(r);
    document.body.innerHTML = '<div class="main"></div>';
    const main = document.querySelector('.main')!;
    // (A box of cards made apart from the page, then put into it.)
    const add = () => { const c = cards(2); document.body.innerHTML = ''; document.body.append(main); main.append(...c.childNodes); };
    arrive();
    add();
    await new Promise(r => setTimeout(r));
    expect(animate).toHaveBeenCalledTimes(2);
    expect(delays()[0]).toBeGreaterThanOrEqual(60);
    animate.mockClear();
    window.dispatchEvent(new PopStateEvent('popstate'));
    arrive();
    add();
    await new Promise(r => setTimeout(r));
    // (The first list of a page gone back to stays put too.)
    cardsIn(cards(2), true);
    arrive({ path: '/b', query: {} }, { path: '/b', query: {} });
    add();
    await new Promise(r => setTimeout(r));
    expect(animate).not.toHaveBeenCalled();
  });
});

describe("a page in its picture's colours", () => {
  let made: number;
  /** Pictures that load (or fail), each 32×32 with the top left quarter red and the rest black. */
  function pictures(fail = false) {
    made = 0;
    vi.stubGlobal('Image', class {
      onload: (() => void) | null = null; onerror: (() => void) | null = null;
      constructor() { made++; }
      set src(_: string) { setTimeout(() => (fail ? this.onerror : this.onload)?.()); }
    });
    const px = new Uint8ClampedArray(32 * 32 * 4);
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) px[(y * 32 + x) * 4] = 255;
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ drawImage() {}, getImageData: () => ({ data: px }) } as never);
  }
  afterEach(() => { delete document.documentElement.dataset.theme; });

  it('each corner its colour, dark (light in the light theme), not too bright; read once per picture and theme', async () => {
    vi.resetModules();
    const { pictureTint } = await import('../src/tint');
    pictures();
    const css = await pictureTint('/t/7');
    expect(css).toBe('radial-gradient(ellipse at 0% 0%, hsl(0 55% 18%), transparent 70%), radial-gradient(ellipse at 100% 0%, hsl(0 0% 18%), transparent 70%), '
      + 'radial-gradient(ellipse at 100% 100%, hsl(0 0% 18%), transparent 70%), radial-gradient(ellipse at 0% 100%, hsl(0 0% 18%), transparent 70%), hsl(0 55% 18%)');
    expect(await pictureTint('/t/7')).toBe(css);
    expect(made).toBe(1);
    document.documentElement.dataset.theme = 'light';
    expect(await pictureTint('/t/7')).toContain('hsl(0 55% 88%)');
    expect(made).toBe(2);
  });

  it("a picture that does not load, or cannot be read: no colours, and not asked again", async () => {
    vi.resetModules();
    const { pictureTint } = await import('../src/tint');
    pictures(true);
    expect(await pictureTint('/t/8')).toBe('');
    expect(await pictureTint('/t/8')).toBe('');
    expect(made).toBe(1);
    pictures();
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ drawImage() {}, getImageData() { throw new Error('tainted'); } } as never);
    expect(await pictureTint('/t/9')).toBe('');
  });
});

describe('the codecs sent along', () => {
  it("what this browser plays besides H.264; nothing when only that", async () => {
    vi.spyOn(HTMLMediaElement.prototype, 'canPlayType').mockImplementation(type => (type.includes('hvc1') || type.includes('av01') ? 'probably' : ''));
    vi.resetModules();
    let m = await import('../src/codecs');
    expect(m.CLIENT_CODECS).toBe('hevc,av1');
    expect(m.codecsQuery()).toBe('?videoCodecs=hevc,av1');
    vi.spyOn(HTMLMediaElement.prototype, 'canPlayType').mockImplementation(() => { throw new Error('no'); });
    vi.resetModules();
    m = await import('../src/codecs');
    expect(m.codecsQuery()).toBe('');
  });
});
