// Arrow keys from poster to poster, like on a TV (a remote control in a TV's browser sends them).
// With a poster (or another of these) focused (Tab gets there), an arrow key moves to the nearest one in
// that direction: across a row, into the next row or grid, up to the banner's or the title's buttons.
// Enter opens it. Anywhere else the arrows scroll the page as always.
import { pref } from './api';

const TARGETS = ['a.card', 'a.person', '.spot-act > *', '.stabs button', '.detail .actions > button', '.detail .actions > div > button']
  .map(s => '.main ' + s).join(', ');
const DIRS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
const calm = () => pref('motion', '1') === '0' || !window.matchMedia || matchMedia('(prefers-reduced-motion: reduce)').matches;

/** The nearest target from cur in that direction; null at the end of a row or of the page. */
export function nearest(cur: Element, dir: [number, number]): HTMLElement | null {
  const a = cur.getBoundingClientRect(), ax = a.left + a.width / 2, ay = a.top + a.height / 2;
  const found: { el: HTMLElement, line: number, near: number }[] = [];
  for (const el of document.querySelectorAll<HTMLElement>(TARGETS)) {
    if (el === cur || (el as HTMLButtonElement).disabled) continue;
    const r = el.getBoundingClientRect();
    if (!r.width) continue; // (not shown)
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    if ((dir[0] ? (x - ax) * dir[0] : (y - ay) * dir[1]) <= 2) continue;
    if (dir[0]) {
      // Sideways only along the same line (overlapping heights): at a row's end the key does nothing, as on a TV.
      if (r.bottom > a.top + 4 && r.top < a.bottom - 4) found.push({ el, line: 0, near: Math.abs(x - ax) });
    } else {
      // Up or down: the next line first (how far its edge is), then the nearest in it; one in view beats
      // one scrolled away in its row.
      const gap = dir[1] > 0 ? r.top - a.bottom : a.top - r.bottom;
      found.push({ el, line: Math.max(0, gap),
        near: Math.max(0, r.left - a.right, a.left - r.right) + Math.abs(x - ax) / 1000 + (r.right < 0 || r.left > innerWidth ? 5000 : 0) });
    }
  }
  const first = Math.min(...found.map(f => f.line));
  let best: HTMLElement | null = null, score = Infinity;
  for (const f of found) if (f.line <= first + 24 && f.near < score) { score = f.near; best = f.el; }
  return best;
}

function onKey(e: KeyboardEvent) {
  const dir = DIRS[e.key];
  if (!dir || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.defaultPrevented) return;
  const cur = document.activeElement;
  // (An open dialog or menu has the arrows to itself.)
  if (!cur || !cur.matches(TARGETS) || document.querySelector('[aria-modal="true"], [role="menu"]')) return;
  const best = nearest(cur, dir);
  if (!best) return; // nothing that way: the page scrolls
  e.preventDefault();
  best.focus({ preventScroll: true });
  best.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: calm() ? 'auto' : 'smooth' });
}

export function useArrows() { document.addEventListener('keydown', onKey); }
