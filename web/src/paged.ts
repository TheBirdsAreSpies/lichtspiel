// A long list loaded a page at a time, as the library and a playlist show it: every title has its place from
// the first page on (null until its page is loaded), so the scroll bar is right at once and a jump can go
// anywhere. The empty places near the screen (v-pending on them) load their page, unless they are only passed
// (dragging the scroll bar).
import { onBeforeUnmount, ref, type Directive } from 'vue';
import { get, list, type Item } from './api';

export interface PagedOptions {
  /** The address of the page starting at start (with its size). */
  url: (start: number, size?: number) => string;
  size: number;
  /** The first page is in: the total is known. */
  first?: () => void;
  error: (message: string) => void;
}

export function usePaged(o: PagedOptions) {
  const items = ref<(Item | null)[]>([]);
  const total = ref<number | null>(null);
  let seq = 0;
  const have = new Set<number>(), busy = new Set<number>();

  async function loadPage(n: number) {
    if (have.has(n) || busy.has(n)) return;
    busy.add(n);
    const mine = seq;
    try {
      const j = await get<{ MediaContainer: { totalSize?: number } }>(o.url(n * o.size));
      if (mine !== seq) return;
      const got = list<Item>(j);
      if (total.value === null) {
        total.value = j.MediaContainer.totalSize ?? got.length;
        items.value = new Array<Item | null>(total.value).fill(null);
        o.first?.();
      }
      items.value.splice(n * o.size, got.length, ...got);
      have.add(n);
    } catch (e) { if (mine === seq) o.error((e as Error).message); } finally {
      if (mine === seq) busy.delete(n);
    }
  }
  /** Forgets everything (other filters or sorting); loadPage(0) starts again. */
  function reset() { seq++; items.value = []; total.value = null; have.clear(); busy.clear(); }
  /** The start of the list as the server has it now (the pages loaded there, at most three): put in place through
   * show() when something changed, the pages after it load again when they are near. keep() false once the answer is
   * there: it is not shown. Says whether what the page has is up to date now. */
  async function renew(keep: () => boolean, show: (put: () => void) => void): Promise<boolean> {
    if (total.value === null || busy.size) return false;
    const mine = seq;
    let k = 1;
    while (k < 3 && have.has(k)) k++;
    const j = await get<{ MediaContainer: { totalSize?: number } }>(o.url(0, k * o.size));
    if (mine !== seq) return true;
    if (busy.size || !keep()) return false;
    const got = list<Item>(j), n = j.MediaContainer.totalSize ?? got.length;
    if (n === total.value && JSON.stringify(got) === JSON.stringify(items.value.slice(0, got.length))) return true;
    show(() => {
      seq++; have.clear();
      for (let i = 0; i < k; i++) have.add(i);
      total.value = n;
      items.value = [...got, ...new Array<Item | null>(Math.max(0, n - got.length)).fill(null)];
    });
    return true;
  }
  /** Asked again since? (For answers of its own, such as the letters, that belong to one list.) */
  const generation = () => seq;
  /** The title at i is gone from the list (the server's pages move up by one). A page that is left with an
   * empty place, the first title of the next page not loaded yet, loads again when it is near. */
  function removeAt(i: number) {
    if (i < 0 || i >= items.value.length) return;
    items.value.splice(i, 1);
    if (total.value) total.value--;
    for (const n of [...have]) if (items.value.slice(n * o.size, (n + 1) * o.size).some(x => !x)) have.delete(n);
  }

  const near = new Set<Element>();
  const io = new IntersectionObserver(es => {
    for (const e of es) {
      if (!e.isIntersecting) { near.delete(e.target); continue; }
      near.add(e.target);
      window.setTimeout(() => {
        if (!near.has(e.target) || !e.target.isConnected) return;
        near.delete(e.target);
        loadPage(Math.floor(Number((e.target as HTMLElement).dataset.i) / o.size));
      }, 150);
    }
  }, { rootMargin: '900px' });
  /** v-pending on an empty place (with data-i): watched while it is there. */
  const vPending: Directive<Element> = { mounted: el => io.observe(el), beforeUnmount: el => { io.unobserve(el); near.delete(el); } };
  onBeforeUnmount(() => io.disconnect());

  return { items, total, loadPage, reset, renew, generation, removeAt, vPending };
}
