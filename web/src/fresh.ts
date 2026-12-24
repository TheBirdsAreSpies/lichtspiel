// New titles come into a page that is open (home, a library): it is read again in place when the server finished
// something (the owner's activity knows), when the browser tab is looked at again, and every few minutes (for
// everyone else). At most every 8 seconds; not in a tab out of sight, and with a menu or dialog open, or while the
// page is not ready for it (scrolled down, titles selected), it waits.
import { onBeforeUnmount, onMounted, watch } from 'vue';
import { activity } from './activity';

const PAUSE = 8000, EVERY = 3 * 60000, AGAIN = 2000;

export function useFresh(load: () => void, ready: () => boolean = () => true) {
  let loadedAt = Date.now(), waiting = 0;
  function refresh(wait = Math.max(0, loadedAt + PAUSE - Date.now())) {
    if (waiting) return;
    waiting = window.setTimeout(() => {
      waiting = 0;
      if (document.hidden) return;
      if (!ready() || document.querySelector('.modal, .item-menu')) { refresh(AGAIN); return; }
      loadedAt = Date.now();
      load();
    }, wait);
  }
  const seenAgain = () => { if (!document.hidden) refresh(); };
  const regularly = window.setInterval(() => refresh(), EVERY);
  watch(() => activity.finished, () => refresh());
  onMounted(() => document.addEventListener('visibilitychange', seenAgain));
  onBeforeUnmount(() => { clearTimeout(waiting); clearInterval(regularly); document.removeEventListener('visibilitychange', seenAgain); });
  /** Asks for it once more (what came could not be shown just then). */
  return { refresh: () => refresh() };
}
