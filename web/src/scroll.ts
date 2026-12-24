// Going back (or forward, or loading the page again): the page where it was left, as in the classic app. A page
// is still empty and short when it is shown again, its titles come a moment later; so the place is gone to each
// time the page grows, until it is there and has settled, or the person scrolls or does something themselves.
// The rows that scroll sideways come back to their place as well.
import type { RouteLocationNormalized, Router } from 'vue-router';

/** A slow server: how long the place is waited for, and how long it is held once reached (ms). */
const WAIT = 15000, SETTLE = 1500;

const strips = new Map<number, Map<string, number>>(); // by the place in the history
let position: number | null = null;
const here = () => { const p = window.history.state && window.history.state.position; return typeof p === 'number' ? p : null; };
const each = (fn: (el: HTMLElement, key: string) => void) => {
  const n = new Map<string, number>();
  document.querySelectorAll<HTMLElement>('.main .strip, .main .stabs').forEach(el => {
    const name = el.matches('.stabs') ? 'stabs' : el.closest('.row')?.querySelector('h2')?.textContent || '';
    const k = (n.get(name) || 0) + 1; n.set(name, k);
    fn(el, name + '#' + k);
  });
};

let stop = () => {};
function restore(top: number, rows: Map<string, number>) {
  stop();
  const left = new Map(rows);
  let over = 0;
  const go = () => {
    each((el, key) => {
      const x = left.get(key); if (x === undefined) return;
      el.scrollTo({ left: x, behavior: 'instant' });
      if (Math.abs(el.scrollLeft - x) < 2) left.delete(key);
    });
    if (Math.abs(window.scrollY - top) >= 1) window.scrollTo({ top, behavior: 'instant' });
    if (!over && Math.abs(window.scrollY - top) < 2 && !left.size) { over = window.setTimeout(stop, SETTLE); }
  };
  const grown = new ResizeObserver(go);
  // (A swipe sideways on a touchpad is how one goes back; it runs on for a moment.)
  const wheel = (e: WheelEvent) => { if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) stop(); };
  const own = () => stop();
  const wait = window.setTimeout(own, WAIT);
  stop = () => {
    stop = () => {};
    grown.disconnect(); clearTimeout(wait); clearTimeout(over);
    window.removeEventListener('wheel', wheel);
    for (const ev of ['touchstart', 'pointerdown', 'keydown']) window.removeEventListener(ev, own, true);
  };
  window.addEventListener('wheel', wheel, { passive: true });
  for (const ev of ['touchstart', 'pointerdown', 'keydown']) window.addEventListener(ev, own, { capture: true, passive: true });
  go();
  grown.observe(document.body);
}

export function scrollBehavior(_to: RouteLocationNormalized, _from: RouteLocationNormalized, saved: { left: number, top: number } | null) {
  stop();
  if (!saved) return { top: 0 };
  restore(saved.top, strips.get(here() ?? -1) || new Map());
  return false as const;
}

export function useScroll(router: Router) {
  // (The page left is still shown here; the history may already stand on the next one.)
  router.beforeEach(() => {
    stop();
    if (position === null) return;
    const of = new Map<string, number>();
    each((el, key) => { if (el.scrollLeft > 0) of.set(key, el.scrollLeft); });
    strips.set(position, of);
  });
  router.afterEach((_to, _from, failure) => { if (!failure) position = here(); });
}
