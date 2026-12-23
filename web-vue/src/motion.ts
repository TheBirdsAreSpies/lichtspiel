// The posters in view come in one after the other (row by row, left to right) when a page is opened, as in
// the classic app (stagger() in web/app.js); the rest are simply there. Not when going back, and not for
// people who asked their system for less motion.
// Each card gets its motion the moment it is put into the page (a MutationObserver runs before the page is
// drawn), so it is never seen first and then made to come in again. A page that draws its posters a moment
// later (a library waiting for its first titles, its empty cards replaced by real ones) gets it then: cards
// are watched for 1.5 seconds after opening, and each card only once.
// Settings → Account: "Animations" off, or how long they take ("motionMs", as in the classic app); the steps
// between the cards scale along.
import type { Router } from 'vue-router';
import { pref } from './api';

export const MOTION_MS = { min: 100, max: 1000, def: 320 };
export const motionMs = () => Math.max(MOTION_MS.min, Math.min(MOTION_MS.max, Number(pref('motionMs')) || MOTION_MS.def));
const calm = () => pref('motion', '1') === '0' || !window.matchMedia || matchMedia('(prefers-reduced-motion: reduce)').matches;
const fadeIn = (el: Element, delay: number) => el.animate([{ opacity: 0, transform: 'translateY(14px)', offset: 0 }],
  { duration: motionMs(), delay, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'backwards' });
/** The last one starts within this many ms (at the standard length), however many cards a big screen shows. */
const LAST_ = 900, STEP_ = 28;
let LAST = LAST_, STEP = STEP_;
/** Read the chosen length when a page opens. */
function pace() { const f = motionMs() / MOTION_MS.def; LAST = LAST_ * f; STEP = STEP_ * f; }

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
    // (Gone back within the 1.5 s the page before still watched: its cards are not this page's to move.)
    if (!failure && (wasBack || calm())) stop();
    if (failure || wasBack || calm() || to.path === from.path && JSON.stringify(to.query) === JSON.stringify(from.query)) return;
    stop();
    const main = document.querySelector('.main'); if (!main) return;
    pace();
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
  pace();
  const cards = [...box.querySelectorAll('.card')].filter(c => !done.has(c));
  const seen = cards.filter(c => inView(c.getBoundingClientRect()));
  cards.forEach(c => done.add(c));
  const step = Math.min(STEP, LAST / (seen.length || 1));
  seen.forEach((c, i) => fadeIn(c, i * step));
}

/** A row or grid whose titles change while it is shown (a new one comes in, one is taken off): the cards that stay slide
 *  to their new place, new ones fade in, as in Plex. before() notes where they are, after() moves them. */
export function rowMotion() {
  let was = new Map<Element, DOMRect>(), start = 0;
  const sliding = new Map<Element, Animation>();
  const cards = (box: Element) => [...box.children].filter(c => c.matches('.card:not(.ph)'));
  return {
    before(box: Element) {
      start = box.scrollLeft;
      was = new Map(cards(box).map(c => [c, c.getBoundingClientRect()]));
    },
    after(box: Element) {
      const now = cards(box), old = [...was.keys()];
      if (now.length === old.length && now.every((c, i) => c === old[i])) return;
      // At its start the row stays there (the browser would follow the card it had snapped to, and hide the new one).
      if (start < 2) box.scrollLeft = 0;
      // Changed again on the way: on from where each one was seen.
      sliding.forEach(a => a.cancel()); sliding.clear();
      if (calm() || !now.some(c => was.has(c))) return;
      const view = box.getBoundingClientRect(), timing = { duration: motionMs(), easing: 'cubic-bezier(.2,.8,.2,1)' };
      for (const c of now) {
        const r = c.getBoundingClientRect(), from = was.get(c);
        const seen = (x: DOMRect) => x.left < view.right && x.right > view.left && x.top < innerHeight && x.bottom > 0;
        if (from === undefined) {
          done.add(c);  // (not once more by a page just opened)
          if (seen(r)) c.animate([{ opacity: 0, transform: 'scale(.9)', offset: 0 }], timing);
        } else if (Math.abs(from.left - r.left) + Math.abs(from.top - r.top) >= 1 && (seen(from) || seen(r))) {
          const a = c.animate([{ transform: `translate(${from.left - r.left}px, ${from.top - r.top}px)`, offset: 0 }], timing);
          sliding.set(c, a);
          a.onfinish = () => { if (sliding.get(c) === a) sliding.delete(c); };
        }
      }
    },
  };
}
