// The posters in view come in one after the other (row by row, left to right) when a page is opened, as in
// the classic app (stagger() in web/app.js); the rest are simply there. Not when going back, and not for
// people who asked their system for less motion.
// Each card gets its motion the moment it is put into the page (a MutationObserver runs before the page is
// drawn), so it is never seen first and then made to come in again. A page that draws its posters a moment
// later (a library waiting for its first titles, its empty cards replaced by real ones) gets it then: cards
// are watched for 1.5 seconds after opening, and each card only once.
import type { Router } from 'vue-router';

const calm = () => !window.matchMedia || matchMedia('(prefers-reduced-motion: reduce)').matches;
const fadeIn = (el: Element, delay: number) => el.animate([{ opacity: 0, transform: 'translateY(14px)', offset: 0 }],
  { duration: 320, delay, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'backwards' });
/** The last one starts within this many ms, however many cards a big screen shows. */
const LAST = 900, STEP = 28;

let back = false;
let watching: MutationObserver | null = null;
let cameBack = false; // the page shown now was gone back to
let done = new WeakSet<Element>();
const inView = (r: DOMRect) => !!r.width && r.top < innerHeight && r.bottom > 0 && r.left < innerWidth && r.right > 0;

function stop() { if (watching) { watching.disconnect(); watching = null; } }

export function useStagger(router: Router) {
  window.addEventListener('popstate', () => { back = true; });
  router.afterEach((to, from, failure) => {
    const wasBack = back; back = false; cameBack = wasBack;
    if (failure || wasBack || calm() || to.path === from.path && JSON.stringify(to.query) === JSON.stringify(from.query)) return;
    stop();
    const main = document.querySelector('.main'); if (!main) return;
    done = new WeakSet<Element>();
    // The cards one look brings (all of a page Vue draws at once) are counted first and spread evenly, as in
    // the classic app: with many the steps get shorter. (Each card's delay capped on its own let the first
    // 32 come one by one and all the others at once.) Cards drawn later go on after those on their way.
    let t0 = 0, last = 0;
    const mine = new MutationObserver(records => {
      const seen: Element[] = [];
      const take = (c: Element) => {
        if (done.has(c)) return;
        done.add(c);
        if (inView(c.getBoundingClientRect())) seen.push(c);
      };
      for (const rec of records) for (const node of rec.addedNodes) {
        if (!(node instanceof Element)) continue;
        if (node.matches('.card:not(.ph)')) take(node);
        node.querySelectorAll('.card:not(.ph)').forEach(take);
      }
      if (!seen.length) return;
      const now = performance.now();
      if (!t0) t0 = now;
      const from = Math.max(60, last - now);
      const room = Math.max(300, LAST + 60 - (now - t0) - from);
      const step = Math.min(STEP, room / seen.length);
      seen.forEach((c, i) => fadeIn(c, from + i * step));
      last = now + from + seen.length * step;
    });
    watching = mine;
    mine.observe(main, { childList: true, subtree: true });
    window.setTimeout(() => { if (watching === mine) stop(); }, 1500);
  });
}

/** A list put into a page that is already open (another season's episodes): all its cards in view come in the
 *  same way, those that did so already stay as they are. opening: the page's first list, not moved on going back. */
export function cardsIn(box: Element, opening = false) {
  if (calm() || (opening && cameBack)) return;
  const cards = [...box.querySelectorAll('.card')].filter(c => !done.has(c));
  const seen = cards.filter(c => inView(c.getBoundingClientRect()));
  cards.forEach(c => done.add(c));
  const step = Math.min(STEP, LAST / (seen.length || 1));
  seen.forEach((c, i) => fadeIn(c, i * step));
}
