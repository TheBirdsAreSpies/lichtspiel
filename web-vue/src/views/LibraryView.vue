<script setup lang="ts">
// A library: every title as a grid of posters, loaded page by page while scrolling, with sorting, the
// filters of the library (in the address: ?f.genre=Drama) and a search inside the library. Sorting and
// filters are kept per library and come back on the next visit.
// The tab "Collections" shows its collections (film series and the ones made by hand); one opens as the
// library filtered to it (?collection=…).
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { api, get, list, picture, pref, savePref, session, type Group, type Hub, type Item, type Playlist } from '../api';
import { fmtDur, fmtNum, plTitle } from '../format';
import PosterRow from '../components/PosterRow.vue';
import { CARD, cardSize, setCardSize } from '../cardSize';
import { chipLabel, fromQuery, type Rule } from '../filters';
import { useFresh } from '../fresh';
import { t } from '../i18n';
import { rowMotion } from '../motion';
import { secIcon } from '../nav';
import { poke } from '../activity';
import { toast } from '../toast';
import AdvancedFilters from '../components/AdvancedFilters.vue';
import FilterButton from '../components/FilterButton.vue';
import Icon from '../components/Icon.vue';
import PosterCard from '../components/PosterCard.vue';
import RandomPick from '../components/RandomPick.vue';
import PickBar from '../components/PickBar.vue';
import ShortDialog from '../components/ShortDialog.vue';
import { usePaged } from '../paged';
import Skeleton from '../components/Skeleton.vue';

const props = defineProps<{ id: string }>();
const PAGE = 60;
// What to sort by (as the classic app), each with the direction it starts in; the arrow beside turns it.
const SORT_FIELDS: [string, string][] = [['title', 'Title'], ['year', 'Year'], ['release_date', 'Release date'], ['critic_rating', 'Critic rating'], ['audience_rating', 'Audience rating'],
  ['user_rating', 'Your rating'], ['content_rating', 'Age rating'], ['duration', 'Length'], ['progress', 'Progress'], ['view_count', 'Plays'], ['added_at', 'Date added'],
  ['last_viewed_at', 'Date played'], ['resolution', 'Resolution'], ['bitrate', 'Bitrate'], ['random', 'Random']];
const SORT_ASC = new Set(['title', 'show', 'content_rating', 'random']);
// (Older kept choices: rating became the critics' one.)
const OLD_SORT: Record<string, string> = { rating: 'critic_rating' };

const route = useRoute();
const router = useRouter();
// The tabs: recommended rows, the titles themselves (''), collections, playlists with something from here, and the genres as tiles.
const TABS: [string, string][] = [['recommended', 'Recommended'], ['', 'Library'], ['collections', 'Collections'], ['playlists', 'Playlists'], ['categories', 'Categories']];
const tab = computed(() => { const v = String(route.query.tab || ''); return TABS.some(x => x[0] === v) ? v : ''; });
const collection = computed(() => (typeof route.query.collection === 'string' ? route.query.collection : ''));
// The filter panel's lists and counts: on what the filters on now leave (within the collection when one is open),
// so with "Unwatched" on only the directors with something unwatched are there. includeAdvanced=1 adds
// "Duplicates", as in the classic page.
const filtersUrl = computed(() => {
  const q = filterParams().toString();
  return `/library/sections/${props.id}/filters?includeAdvanced=1${q ? '&' + q : ''}`;
});
const section = computed(() => session.sections.find(s => String(s.id) === props.id));
const kept = (() => { try { return JSON.parse(localStorage.getItem('vue-lib:' + props.id) || '{}'); } catch { return {}; } })();
const sort = ref<string>((() => { const [f, d] = String(kept.sort || 'title:asc').split(':'); const g = OLD_SORT[f] || f; return SORT_FIELDS.some(x => x[0] === g) ? g + ':' + (d || 'asc') : 'title:asc'; })());
const sortField = computed({ get: () => sort.value.split(':')[0], set: f => { sort.value = f + ':' + (SORT_ASC.has(f) ? 'asc' : 'desc'); } });
const sortDesc = computed(() => sort.value.endsWith(':desc'));
function turnSort() { sort.value = sortField.value + ':' + (sortDesc.value ? 'asc' : 'desc'); }

// The dice: one title at random from what the filters leave.
const rolled = ref<Item | null>(null);
const short = ref(false);
async function randomPick() {
  if (!total.value) return;
  const p = filterParams(); p.set('sort', sort.value); p.set('start', String(Math.floor(Math.random() * total.value))); p.set('size', '1');
  try { rolled.value = list<Item>(await get(`/library/sections/${props.id}/all?${p}`))[0] || null; } catch (e) { error.value = (e as Error).message; }
}
const active = computed(() => fromQuery(route.query));
// What the library lists (a show library: shows, seasons or episodes), years and the file type, in the address too.
const EXTRA = ['type', 'from', 'to', 'container'] as const;
const extra = computed(() => Object.fromEntries(EXTRA.map(k => [k, typeof route.query[k] === 'string' ? String(route.query[k]) : '']).filter(([, x]) => x)) as Record<string, string>);
const sortFields = computed(() => (extra.value.type === 'season' || extra.value.type === 'episode' ? [['show', 'TV show'] as [string, string], ...SORT_FIELDS] : SORT_FIELDS));
const CONTAINERS = ['mkv', 'mp4', 'avi', 'mov', 'ts', 'm2ts', 'wmv', 'webm', 'mpg'];
const moreOpen = ref(!!(route.query.from || route.query.to || route.query.container));
async function scanNow() {
  try { await api('POST', `/library/sections/${props.id}/refresh`); toast(t('Scanning {name}', { name: section.value?.title || '' })); poke(); } catch (e) { toast((e as Error).message, 6000); }
}
function setExtra(k: string, val: string) {
  const q: Record<string, string> = {};
  for (const [key, x] of Object.entries(route.query)) if (typeof x === 'string' && key !== 'tab' && key !== k) q[key] = x;
  if (k === 'type') {
    // Another kind of title: its own filters and sorting.
    for (const key of Object.keys(q)) if (key.startsWith('f.') || key === 'rules' || key === 'rmatch') delete q[key];
    sort.value = val === 'season' || val === 'episode' ? 'show:asc' : 'title:asc';
  }
  if (val) q[k] = val;
  router.replace({ query: q });
}
// The advanced filters (rules) in the address: ?rules=[{field, op, value}…]&rmatch=any.
const rulesText = computed(() => (typeof route.query.rules === 'string' ? route.query.rules : ''));
const rmatch = computed(() => route.query.rmatch === 'any');
const rules = computed<Rule[]>(() => { try { return rulesText.value ? JSON.parse(rulesText.value) : []; } catch { return []; } });
const advancedOpen = ref(false);
const q = ref('');
// Every title has its place from the first page on (null until its page is loaded), so the scroll bar is
// right at once and a letter can jump anywhere; the empty cards near the screen load their page (paged.ts).
const error = ref('');
const { items, total, loadPage, reset, renew, generation, vPending } = usePaged({ url, size: PAGE, first: () => loadLetters(), error: m => { error.value = m; } });
const gridEl = ref<HTMLElement | null>(null);

// A big library (more than ALL titles) draws only the cards within MARGIN px of the screen, as the classic
// app does (pickGrid in web/app.js): thousands of cards at once would keep the page empty for a long while.
// Two blocks above and below stand for the rows not drawn, so the scroll bar and the letters stay right.
const ALL = 2000, MARGIN = 1500;
const lo = ref(0), hi = ref(0);
let cols = 1, rowH = 300, gap = 0;
// (cols, rowH and gap are no refs; tick tells the blocks above and below that they changed.)
const tick = ref(0);
const big = computed(() => items.value.length > ALL);
const shown = computed(() => {
  const all = items.value;
  const [a, b] = big.value ? [lo.value, Math.min(hi.value, all.length)] : [0, all.length];
  const out: { it: Item | null, i: number }[] = [];
  for (let i = a; i < b; i++) out.push({ it: all[i], i });
  return out;
});
const rowsTo = (n: number) => Math.ceil(n / cols);
const spaceAbove = computed(() => (tick.value >= 0 && big.value && lo.value > 0 ? rowsTo(lo.value) * rowH - gap : 0));
const spaceBelow = computed(() => { void tick.value; const r = big.value ? rowsTo(items.value.length) - rowsTo(hi.value) : 0; return r > 0 ? r * rowH - gap : 0; });
/** The columns and a row's height (with its gap), from the cards on the screen. */
function measure() {
  const g = gridEl.value; if (!g) return;
  cols = Math.max(1, getComputedStyle(g).gridTemplateColumns.split(' ').filter(Boolean).length);
  gap = parseFloat(getComputedStyle(g).rowGap) || 0;
  const a = g.querySelector<HTMLElement>(`[data-i="${lo.value}"]`), b = g.querySelector<HTMLElement>(`[data-i="${lo.value + cols}"]`);
  if (a && b && b.offsetTop > a.offsetTop) rowH = b.offsetTop - a.offsetTop;
  else if (a && a.offsetHeight) rowH = a.offsetHeight + gap;
}
/** The cards for the screen with its top `y` px below the grid's top, and `margin` px more above and below. */
function range(y: number, margin: number): [number, number] {
  const n = items.value.length, rows = rowsTo(n);
  const r0 = Math.min(rows - 1, Math.max(0, Math.floor((y - margin) / rowH)));
  const r1 = Math.max(r0 + 1, Math.ceil((y + innerHeight + margin) / rowH));
  return [r0 * cols, Math.min(n, r1 * cols)];
}
const gridY = () => (gridEl.value ? -gridEl.value.getBoundingClientRect().top : 0);
/** Moves the window when the screen comes near its edge (half the margin), so not every scroll step changes it. */
function syncWindow() {
  if (!big.value || !gridEl.value) return;
  const y = gridY();
  const [a, b] = range(y, MARGIN / 2);
  if (lo.value <= a && hi.value >= b) return;
  [lo.value, hi.value] = range(y, MARGIN);
}
/** Another poster size or window width: other rows. The title at the top of the screen stays there. */
async function relayout() {
  if (!big.value || !gridEl.value) return;
  const y = gridY(), inside = y > 0;
  const first = inside ? Math.floor(y / rowH) * cols : 0, into = inside ? Math.min(y - Math.floor(y / rowH) * rowH, rowH) : 0;
  measure();
  [lo.value, hi.value] = range(Math.floor(first / cols) * rowH + into, MARGIN);
  await nextTick();
  measure(); tick.value++;
  [lo.value, hi.value] = range(Math.floor(first / cols) * rowH + into, MARGIN);
  await nextTick();
  if (inside && gridEl.value) window.scrollTo(0, window.scrollY + gridEl.value.getBoundingClientRect().top + Math.floor(first / cols) * rowH + into);
  syncWindow();
}
// The first page laid out the library: a first window from an estimate, then measured on the real cards.
watch(big, async on => {
  if (!on) return;
  await nextTick();
  const g = gridEl.value; if (!g) return;
  cols = Math.max(1, getComputedStyle(g).gridTemplateColumns.split(' ').filter(Boolean).length);
  rowH = (g.clientWidth / cols) * 1.5 + 60; tick.value++;
  [lo.value, hi.value] = range(gridY(), MARGIN);
  await nextTick();
  relayout();
});
let gridWidth = 0;
const resized = new ResizeObserver(() => { const w = gridEl.value ? gridEl.value.clientWidth : 0; if (w && w !== gridWidth) { gridWidth = w; relayout(); } });
watch(gridEl, (el, old) => { if (old) resized.unobserve(old); if (el) resized.observe(el); });
watch(cardSize, () => nextTick(relayout));

/** The filters as a query (without sorting and paging; the letters use it as well). */
function filterParams() {
  const p = new URLSearchParams();
  for (const [f, v] of Object.entries(active.value)) p.set(f, v);
  if (q.value.trim()) p.set('q', q.value.trim());
  if (collection.value) p.set('collection', collection.value);
  if (rules.value.length) { p.set('rules', rulesText.value); if (rmatch.value) p.set('rmatch', 'any'); }
  const e = extra.value;
  if (e.type) p.set('type', e.type);
  if (e.from) p.set('year>', e.from);
  if (e.to) p.set('year<', e.to);
  if (e.container) p.set('container', e.container);
  return p;
}
function url(start: number, size = PAGE) {
  const p = filterParams();
  p.set('sort', sort.value.replace(/^show:/, 'episode_order:')); p.set('start', String(start)); p.set('size', String(size));
  return `/library/sections/${props.id}/all?${p}`;
}

// ---- selecting titles (the circle on a poster, Ctrl or Shift with a click): the bar at the bottom acts on them.
const picked = ref(new Set<number>());
let lastPick = -1;
function pick(i: number, e: MouseEvent) {
  const s = new Set(picked.value);
  if (e.shiftKey && lastPick >= 0) { for (let k = Math.min(lastPick, i); k <= Math.max(lastPick, i); k++) if (items.value[k]) s.add(k); }
  else if (s.has(i)) s.delete(i); else s.add(i);
  lastPick = i; picked.value = s;
}
const pickedItems = computed(() => [...picked.value].sort((a, b) => a - b).map(i => items.value[i]).filter((x): x is Item => !!x));
function clearPicks() { picked.value = new Set(); lastPick = -1; }
function pickAll() { picked.value = new Set(items.value.map((x, i) => (x ? i : -1)).filter(i => i >= 0)); }
// Titles that changed (watched, edited, merged): read again where they are; none given: the whole list.
async function refreshPicked(ids: number[]) {
  if (!ids.length) { restart(); return; }
  for (const id of ids) {
    const i = items.value.findIndex(x => x && x.id === id);
    if (i < 0) continue;
    try { const fresh = list<Item>(await get('/library/metadata/' + id))[0]; if (fresh) items.value.splice(i, 1, { ...items.value[i], ...fresh }); } catch { /* keep it */ }
  }
}
const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && picked.value.size) clearPicks(); };

function restart() {
  clearPicks();
  reset(); error.value = ''; lo.value = hi.value = 0;
  marks.value = []; pos.value = -1;
  // (Not while the collections show: their address has no filters, and the kept ones stay.)
  if (!tab.value) try { localStorage.setItem('vue-lib:' + props.id, JSON.stringify({ sort: sort.value, filters: active.value, rules: rulesText.value, rmatch: rmatch.value, extra: extra.value })); } catch { /* none */ }
  loadPage(0);
}
let typing = 0;
// New titles come in while the library is open (fresh.ts), the others slide aside: only near its top and with
// nothing selected, so nothing moves under someone further down; there it waits until they are back up. Not in
// random order (each answer has another one). The recommended rows as well; the other tabs stay as they are.
const motion = rowMotion();
const atTop = () => !tab.value && window.scrollY < 200 && !picked.value.size && sortField.value !== 'random' && total.value !== null;
async function renewed() {
  try {
    if (tab.value === 'recommended') { hubs.value = list<Hub>(await get(`/hubs/sections/${props.id}`), 'Hub'); return; }
    const done = await renew(atTop, async put => {
      const y = window.scrollY, g = gridEl.value;
      if (g) motion.before(g);
      put();
      if ((total.value || 0) <= PAGE / 2) marks.value = []; else loadLetters();
      await nextTick();
      if (gridEl.value && g) { motion.after(gridEl.value); if (window.scrollY !== y) window.scrollTo({ top: y, behavior: 'instant' }); }
    });
    if (!done) refresh();
  } catch { /* the next round tries again */ }
}
const { refresh } = useFresh(renewed, () => (tab.value === 'recommended' ? hubs.value !== null : atTop()));
watch([sort, () => JSON.stringify(active.value), () => JSON.stringify(extra.value), collection, rulesText, rmatch], restart);

/** Puts a filter on (or takes it off with ''); the collections tab gives way to the titles. */
function setFilter(f: string, v: string) {
  const q: Record<string, string> = {};
  for (const [k, x] of Object.entries(route.query)) if (typeof x === 'string' && k !== 'tab' && k !== 'f.' + f) q[k] = x;
  if (v) q['f.' + f] = v;
  router.replace({ query: q });
}
/** Kept filters as an address query (?f.genre=…, the rules). */
function asQuery(k: { filters?: Record<string, string>, rules?: string, rmatch?: boolean, extra?: Record<string, string> }): Record<string, string> {
  const q: Record<string, string> = { ...(k.extra || {}), ...Object.fromEntries(Object.entries(k.filters || {}).map(([f, v]) => ['f.' + f, v])) };
  if (k.rules) { q.rules = k.rules; if (k.rmatch) q.rmatch = 'any'; }
  return q;
}
/** The kept filters as an address query, for going back from the collections to the titles. */
function keptQuery(): Record<string, string> {
  try { return asQuery(JSON.parse(localStorage.getItem('vue-lib:' + props.id) || '{}')); } catch { return {}; }
}
function clearFilters() {
  const q: Record<string, string> = {};
  for (const [k, x] of Object.entries(route.query)) if (typeof x === 'string' && !k.startsWith('f.') && k !== 'rules' && k !== 'rmatch' && k !== 'from' && k !== 'to' && k !== 'container') q[k] = x;
  router.replace({ query: q });
}
/** Applies the advanced filters (none: takes them off). */
function setRules(list: Rule[], any: boolean) {
  advancedOpen.value = false;
  const q: Record<string, string> = {};
  for (const [k, x] of Object.entries(route.query)) if (typeof x === 'string' && k !== 'tab' && k !== 'rules' && k !== 'rmatch') q[k] = x;
  if (list.length) { q.rules = JSON.stringify(list); if (any) q.rmatch = 'any'; }
  router.replace({ query: q });
}
// Opened without a choice: the filters of the last visit come back (an older "unwatched" tick too).
const saved: Record<string, string> = kept.filters || (kept.unwatched ? { [section.value && section.value.type === 'show' ? 'unwatched_leaves' : 'unwatched']: 'true' } : {});
const restoring = !tab.value && !collection.value && !Object.keys(active.value).length && !rulesText.value && !Object.keys(extra.value).length && (Object.keys(saved).length > 0 || !!kept.rules || Object.keys(kept.extra || {}).length > 0);
if (restoring) router.replace({ query: asQuery({ filters: saved, rules: kept.rules, rmatch: kept.rmatch, extra: kept.extra }) });
watch(q, () => { clearTimeout(typing); typing = window.setTimeout(restart, 300); });

// ---- the letters at the side (sorted by title): a click jumps to the letter's first title; on a phone the
// finger, resting a moment on the bar, runs down it and the list follows.
interface Mark { key: string, size: number, ranges: [number, number][] }
const marks = ref<Mark[]>([]);
const current = ref('');
const letterBox = ref<HTMLElement | null>(null);
async function loadLetters() {
  if (sort.value !== 'title:asc' || (total.value || 0) <= PAGE / 2) return;
  const mine = generation();
  try {
    const r = await get<{ MediaContainer: { Directory?: { key: string, size: number, start?: number, end?: number }[] } }>(`/library/sections/${props.id}/firstCharacter?${filterParams()}`);
    if (mine !== generation()) return;
    // A letter can have several runs in the list (Ä/Ö/Ü sort behind Z): one button, all its places.
    const by = new Map<string, Mark>();
    let sum = 0;
    for (const d of r.MediaContainer.Directory || []) {
      const from = d.start ?? sum, to = d.end ?? sum + d.size;
      sum += d.size;
      const m = by.get(d.key) || { key: d.key, size: 0, ranges: [] };
      m.size += d.size; m.ranges.push([from, to]); by.set(d.key, m);
    }
    marks.value = [...by.values()];
    onScroll();
  } catch { /* no letters */ }
}
const firstOf = (m: Mark) => Math.min(...m.ranges.map(r => r[0]));
// The letter just chosen stays lit for a moment, whatever is under the top bar.
let forced = '', forcedAt = 0;
// Where the posters begin on the screen: under the top bar and the library's bar, which stays on top once the
// title and the tabs above it have scrolled away (stuckBottom: where it ends then).
const topBar = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--top')) || 60;
const headBottom = () => {
  const h = document.querySelector('.libhead');
  return h ? h.getBoundingClientRect().bottom : topBar();
};
const stuckBottom = () => topBar() + (document.querySelector<HTMLElement>('.libhead')?.offsetHeight || 0);
const stuck = ref(false);
function syncStuck() { const h = document.querySelector('.libhead'); stuck.value = !!h && h.getBoundingClientRect().top < topBar() + 1; }
const toTop = () => window.scrollTo({ top: 0, behavior: 'smooth' });
// On a phone the letters run from just under the library's bar (which stays on top and is as tall as its
// rows of controls and filters) to the bar at the bottom, as in the classic app.
function placeLetters() { if (letterBox.value) letterBox.value.style.setProperty('--lt', Math.round(headBottom() + 6) + 'px'); }
const headSized = new ResizeObserver(placeLetters);
watch(letterBox, () => { headSized.disconnect(); const h = document.querySelector('.libhead'); if (h) headSized.observe(h); placeLetters(); });
// A click on a letter glides there; running a finger down the letters jumps at once.
async function jump(m: Mark, smooth = false) {
  const i = Math.min(firstOf(m), (total.value || 1) - 1);
  forced = m.key; forcedAt = Date.now() + (smooth ? 700 : 0); current.value = m.key;
  const target = () => {
    const g = gridEl.value; if (!g) return null;
    const el = g.querySelector(`[data-i="${i}"]`);
    // (In a big library its card may not be drawn: its row's place.)
    const top = el ? el.getBoundingClientRect().top : big.value ? g.getBoundingClientRect().top + Math.floor(i / cols) * rowH : null;
    return top === null ? null : Math.round(top + window.scrollY - stuckBottom() - 12);
  };
  const y = target();
  if (y === null) return;
  window.scrollTo({ top: y, behavior: smooth ? 'smooth' : 'auto' });
  if (!smooth) syncWindow();
  await loadPage(Math.floor(i / PAGE));
  await nextTick();
  // The real cards may be a little taller than the empty ones: line up again once there, if nobody scrolled
  // elsewhere meanwhile.
  const again = () => { const y2 = target(); if (y2 !== null && Math.abs(window.scrollY - y) < 3 && Math.abs(y2 - y) >= 1) window.scrollTo({ top: y2, behavior: 'auto' }); };
  if (smooth && Math.abs(window.scrollY - y) >= 3 && 'onscrollend' in window) window.addEventListener('scrollend', again, { once: true });
  else again();
}
// Where you are: the first card under the top bar lights its letter.
let raf = 0;
// (Also the place in the list beside the count: the first card under the top bar.)
const pos = ref(-1);
const countText = computed(() => {
  const n = total.value || 0;
  return pos.value >= 0 && n > PAGE ? t('{pos} / {total}', { pos: fmtNum(pos.value + 1), total: fmtNum(n) }) : n === 1 ? t('1 item') : t('{n} items', { n: fmtNum(n) });
});
function onScroll() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    syncWindow();
    syncStuck();
    placeLetters();
    if (forced && Date.now() - forcedAt < 800) return;
    forced = '';
    const g = gridEl.value; if (!g) return;
    const r = g.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + 20, Math.max(headBottom() + 40, r.top + 20));
    const card = hit && (hit.closest('[data-i]') as HTMLElement | null);
    if (!card) return;
    const i = Number(card.dataset.i);
    pos.value = window.scrollY > 40 ? i : -1;
    const m = marks.value.find(x => x.ranges.some(([a, b]) => i >= a && i < b));
    if (m) current.value = m.key;
  });
}
const bubble = ref('');
const bubbleTop = ref(0);
let scrubbing = false, holdTimer = 0, holdY = 0, lastY = 0, scrubKey = '';
function scrubAt(y: number) {
  bubbleTop.value = Math.round(Math.max(70, Math.min(innerHeight - 170, y - 110)));
  const box = letterBox.value; if (!box) return;
  let best: Mark | null = null, dist = Infinity;
  box.querySelectorAll('button').forEach((b, n) => {
    const r = b.getBoundingClientRect(), d = Math.abs(y - (r.top + r.height / 2));
    if (d < dist) { dist = d; best = marks.value[n]; }
  });
  const m = best as Mark | null;
  if (!m || m.key === scrubKey) return;
  scrubKey = m.key; bubble.value = m.key;
  jump(m);
}
// The bar sits where a thumb scrolls the page, so it only takes the finger after it rests a moment; a finger
// that moves at once scrolls the page as usual. A tap still jumps to the letter.
function scrubEnd() { clearTimeout(holdTimer); holdTimer = 0; scrubbing = false; bubble.value = ''; }
function touchStart(e: TouchEvent) {
  scrubEnd();
  if (e.touches.length !== 1 || !marks.value.length) return;
  holdY = lastY = e.touches[0].clientY;
  holdTimer = window.setTimeout(() => { holdTimer = 0; scrubbing = true; scrubKey = ''; scrubAt(lastY); }, 180);
}
function touchMove(e: TouchEvent) {
  lastY = e.touches[0].clientY;
  if (scrubbing) {
    if (!e.cancelable) { scrubEnd(); return; }
    e.preventDefault();
    scrubAt(lastY);
  } else if (holdTimer && Math.abs(lastY - holdY) > 8) scrubEnd();
}
function touchEnd(e: TouchEvent) { if (scrubbing) e.preventDefault(); scrubEnd(); }

// (While the kept filters are being put into the address, the page waits for them.)
onMounted(() => {
  window.addEventListener('scroll', onScroll, { passive: true }); window.addEventListener('keydown', onKey);
  if (tab.value) loadTab(tab.value); else if (!restoring) loadPage(0);
});
onBeforeUnmount(() => { resized.disconnect(); headSized.disconnect(); window.removeEventListener('scroll', onScroll); window.removeEventListener('keydown', onKey); cancelAnimationFrame(raf); scrubEnd(); });

// ---- collections
const groups = ref<Group[] | null>(null);
// "Hide watched" (kept with the account): each collection counts what is left, and fully seen ones go to the end.
const hideSeen = ref(pref('colHideWatched', '0') === '1');
watch(hideSeen, v => { savePref('colHideWatched', v ? '1' : '0').catch(() => {}); });
const left = (g: Group) => g.childCount - (g.viewedLeafCount || 0);
const ordered = (all: Group[]) => (hideSeen.value ? [...all.filter(g => left(g) > 0), ...all.filter(g => left(g) <= 0)] : all);
// The ones a plugin fills from lists (IMDb Top 250 …) first, under a heading of their own: among the many
// film series they were hard to find.
const groupSets = computed(() => {
  const all = groups.value || [], smart = all.filter(g => g.smart), rest = all.filter(g => !g.smart);
  return smart.length ? [{ title: 'From lists', list: ordered(smart) }, { title: 'Film series and your own', list: ordered(rest) }].filter(x => x.list.length) : [{ title: '', list: ordered(rest) }];
});
async function loadGroups() {
  if (groups.value) return;
  try { groups.value = list<Group>(await get(`/library/sections/${props.id}/collections`)); } catch (e) { error.value = (e as Error).message; }
}
watch(tab, async v => {
  if (v) { loadTab(v); return; }
  await nextTick();
  if (!items.value.length) restart();
});
// ---- recommended, playlists, categories (each read once per visit)
const hubs = ref<Hub[] | null>(null);
const pls = ref<Playlist[] | null>(null);
interface Cat { title: string, art?: string, thumb?: string, childCount: number }
const cats = ref<Cat[] | null>(null);
async function loadTab(v: string) {
  try {
    if (v === 'collections') await loadGroups();
    else if (v === 'recommended' && !hubs.value) hubs.value = list<Hub>(await get(`/hubs/sections/${props.id}`), 'Hub');
    else if (v === 'playlists' && !pls.value) pls.value = list<Playlist>(await get(`/playlists?section=${props.id}&sort=title`));
    else if (v === 'categories' && !cats.value) cats.value = list<Cat>(await get(`/library/sections/${props.id}/categories`));
  } catch (e) { error.value = (e as Error).message; }
}
const catImg = (c: Cat) => picture(c.art || c.thumb, 480);
const openCat = (c: Cat) => router.push({ query: { 'f.genre': c.title } });
const openGroup = (g: Group) => router.push({ query: { collection: g.title } });
// The open collection as a row on this person's home page (null until known).
const onHome = ref<boolean | null>(null);
watch([collection, () => props.id], async ([c]) => {
  onHome.value = null;
  if (!c) return;
  await loadGroups();
  if (collection.value === c) onHome.value = !!groups.value?.some(g => g.title === c && g.onHome);
}, { immediate: true });
async function toggleHome() {
  const on = !onHome.value;
  try {
    await api('PUT', `/library/sections/${props.id}/collections/home`, { title: collection.value, on });
    onHome.value = on;
    const g = groups.value?.find(x => x.title === collection.value);
    if (g) g.onHome = on;
  } catch (e) { toast((e as Error).message, 6000); }
}
const seenOf = (g: Group) => (left(g) > 0 ? t('{n} of {total} seen', { n: g.viewedLeafCount || 0, total: g.childCount }) : t('All seen'));
const unseen = (g: Group) => (left(g) > 0 ? t('{n} of {total} not seen', { n: left(g), total: g.childCount }) : t('All seen'));
</script>

<template>
  <div>
    <p v-if="!section" class="empty">{{ t('Library not found.') }}</p>
    <template v-else>
      <div class="libtop">
      <div v-if="collection" class="crumbs dim"><RouterLink :to="{ query: { tab: 'collections' } }">{{ section.title }} · {{ t('Collections') }}</RouterLink> ›</div>
      <div class="lib-head">
        <h1><Icon v-if="!collection" :name="secIcon(section.type)" />{{ collection || section.title }}</h1>
        <span v-if="!tab && total !== null" class="count" :title="t('{n} shown', { n: total })">{{ countText }}</span>
      </div>
      <div v-if="!collection" class="tabs flat">
        <button v-for="[k, l] in TABS" :key="k" :class="{ on: tab === k }" @click="router.replace({ query: k ? { tab: k } : keptQuery() })">{{ t(l) }}</button>
      </div>
      </div>
      <!-- The controls and filter chips stay at the top; the title and the tabs scroll away with the posters. -->
      <div v-if="!tab" class="libhead" :class="{ stuck }">
      <!-- As the classic app's bar: the controls in a panel; on a phone the ones used less often fold away behind "More". -->
      <div class="bar-tools" :class="{ open: moreOpen }">
        <select v-if="section.type === 'show'" :value="extra.type || ''" :aria-label="t('Show')" @change="setExtra('type', ($event.target as HTMLSelectElement).value)">
          <option value="">{{ t('Shows') }}</option><option value="season">{{ t('Seasons') }}</option><option value="episode">{{ t('Episodes') }}</option>
        </select>
        <select v-if="section.type === 'music'" :value="extra.type || ''" :aria-label="t('Show')" @change="setExtra('type', ($event.target as HTMLSelectElement).value)">
          <option value="">{{ t('Artists') }}</option><option value="album">{{ t('Albums') }}</option><option value="track">{{ t('Songs') }}</option>
        </select>
        <FilterButton :url="filtersUrl" :active="active" :remember-key="'vue-libFilter:' + id" :advanced="rules.length" @set="setFilter" @advanced="advancedOpen = true" />
        <select v-model="sortField" :aria-label="t('Sort')" :title="t('Sort')">
          <option v-for="[v, l] in sortFields" :key="v" :value="v">{{ t(l) }}</option>
        </select>
        <button v-if="sortField !== 'random'" class="dirbtn" :title="sortDesc ? t('Descending') : t('Ascending')" :aria-label="sortDesc ? t('Descending') : t('Ascending')" @click="turnSort">{{ sortDesc ? '↓' : '↑' }}</button>
        <button v-if="(total || 0) > 1" class="dirbtn opt" :title="t('Pick one at random')" :aria-label="t('Pick one at random')" @click="randomPick">🎲</button>
        <button v-if="section.type === 'movie' || section.type === 'show'" class="dirbtn opt" :title="t('Something short')" :aria-label="t('Something short')" @click="short = true">⏱</button>
        <button class="toolsmore" :class="{ on: extra.from || extra.to || extra.container || q }" :aria-expanded="moreOpen" @click="moreOpen = !moreOpen">{{ t('More') }} {{ moreOpen ? '▴' : '▾' }}</button>
        <input :value="extra.from || ''" type="number" min="1800" max="2200" class="year opt" :placeholder="t('Year from')" :aria-label="t('Year from')" @change="setExtra('from', ($event.target as HTMLInputElement).value.trim())">
        <input :value="extra.to || ''" type="number" min="1800" max="2200" class="year opt" :placeholder="t('Year to')" :aria-label="t('Year to')" @change="setExtra('to', ($event.target as HTMLInputElement).value.trim())">
        <select :value="extra.container || ''" class="opt" :aria-label="t('File type')" @change="setExtra('container', ($event.target as HTMLSelectElement).value)">
          <option value="">{{ t('Any file type') }}</option>
          <option v-for="c in CONTAINERS" :key="c" :value="c">{{ c.toUpperCase() }}</option>
        </select>
        <input v-model="q" type="search" class="title-q opt" :placeholder="t('Filter by title')" :aria-label="t('Filter by title')">
        <span v-if="total !== null" class="count" :title="t('{n} shown', { n: total })">{{ countText }}</span>
        <!-- (While the title is out of sight its name stands small in the free room; a click goes back up to it.) -->
        <span class="grow"><button v-if="stuck" class="linkbtn libname" :title="t('Back to the top')" @click="toTop"><Icon v-if="!collection" :name="secIcon(section.type)" /><span>{{ collection || section.title }}</span></button></span>
        <label class="size" :title="t('Poster size')">
          <span class="dim small-mark">▮</span>
          <input type="range" :min="CARD.min" :max="CARD.max" step="10" :value="cardSize" :aria-label="t('Poster size')" @input="setCardSize(Number(($event.target as HTMLInputElement).value))">
          <span class="dim big-mark">▮</span>
        </label>
        <button v-if="collection && onHome !== null" @click="toggleHome">{{ onHome ? t('Remove from home') : t('Show on home') }}</button>
        <button v-if="session.me?.admin && !collection" class="opt" @click="scanNow">{{ t('Scan now') }}</button>
      </div>
      <div v-if="Object.keys(active).length || rules.length" class="chips">
        <button v-for="(v, f) in active" :key="f" class="chip" :title="t('Remove this filter')" @click="setFilter(String(f), '')">{{ chipLabel(String(f), v) }} <span aria-hidden="true">×</span></button>
        <button v-if="rules.length" class="chip" :title="t('Advanced filters')" @click="advancedOpen = true">{{ t('Advanced filters ({n})', { n: rules.length }) }}</button>
        <button v-if="Object.keys(active).length + (rules.length ? 1 : 0) > 1" class="linkbtn" @click="clearFilters">{{ t('Clear filters') }}</button>
      </div>
      </div>
      <p v-if="error" class="err">{{ error }}</p>
      <template v-if="tab === 'recommended'">
        <div v-if="hubs === null" class="grid"><div v-for="n in 8" :key="n" class="card ph"><div class="poster skel"></div></div></div>
        <template v-else-if="hubs.length"><PosterRow v-for="h in hubs" :key="h.title" :title="t(h.title)" :items="h.Metadata || []" /></template>
        <p v-else class="empty">{{ t('Nothing to recommend yet. Rows appear once the library has titles.') }}</p>
      </template>
      <template v-else-if="tab === 'playlists'">
        <Skeleton v-if="pls === null" :n="6" />
        <div v-else-if="pls.length" class="list">
          <div v-for="pl in pls" :key="pl.id" class="li">
            <RouterLink :to="'/playlist/' + pl.id" class="li-thumb tall">
              <img v-if="(pl.thumbs || []).length" :src="picture((pl.thumbs || [])[0], 120)" loading="lazy" alt="">
              <div v-else class="initials">♪</div>
            </RouterLink>
            <div class="grow">
            <RouterLink :to="'/playlist/' + pl.id"><b>{{ plTitle(pl) }}</b></RouterLink>
            <div class="dim">{{ [pl.smart || pl.kind === 'smart' ? t('Smart playlist') : t('Playlist'), t('{n} items', { n: pl.leafCount ?? 0 }), pl.duration ? fmtDur(pl.duration) : ''].filter(Boolean).join(' · ') }}</div>
          </div></div>
        </div>
        <p v-else class="empty">{{ t('No playlists with anything from this library yet.') }}</p>
      </template>
      <template v-else-if="tab === 'categories'">
        <div v-if="cats === null" class="cats"><div v-for="n in 8" :key="n" class="cat skel"></div></div>
        <div v-else-if="cats.length" class="cats">
          <button v-for="c in cats" :key="c.title" type="button" class="cat" @click="openCat(c)">
            <img v-if="c.art || c.thumb" :src="catImg(c)" loading="lazy" alt="">
            <div>{{ c.title }}<small>{{ t('{n} items', { n: c.childCount }) }}</small></div>
          </button>
        </div>
        <p v-else class="empty">{{ t('No categories yet. They come from the genres of the movies and shows.') }}</p>
      </template>
      <template v-else-if="tab === 'collections'">
        <label v-if="groups && groups.length" class="chk gap"><input v-model="hideSeen" type="checkbox"> {{ t('Hide watched') }}</label>
        <div v-if="groups === null" class="grid"><div v-for="n in 12" :key="n" class="card ph"><div class="poster skel"></div></div></div>
        <template v-else-if="groups.length">
        <template v-for="set in groupSets" :key="set.title">
        <h2 v-if="set.title">{{ t(set.title) }}</h2>
        <div class="grid">
          <a v-for="g in set.list" :key="g.title" href="#" class="card" :class="{ done: hideSeen && left(g) <= 0 }" @click.prevent="openGroup(g)">
            <div class="poster">
              <img v-if="g.thumb" :src="picture(g.thumb, 360)" loading="lazy" alt="" @load="($event.target as HTMLElement).classList.add('in')">
              <!-- Watched: all of it a tick (as a watched title), some of it a bar with how much. -->
              <span v-if="left(g) <= 0" class="seen" :title="t('Watched')"><Icon name="check" /></span>
              <span v-else class="badge">{{ hideSeen ? left(g) : g.childCount }}</span>
              <div v-if="left(g) > 0 && g.viewedLeafCount" class="bar"><i :style="{ width: (g.viewedLeafCount / g.childCount) * 100 + '%' }"></i></div>
            </div>
            <div class="t" :title="g.title">{{ g.title }}</div>
            <div class="s">{{ hideSeen ? unseen(g) : g.viewedLeafCount ? seenOf(g) : t('{n} items', { n: g.childCount }) }}</div>
          </a>
        </div>
        </template>
        </template>
        <p v-else class="empty">{{ t('No collections yet. Film series are added when details are downloaded; add your own under Edit details → Collections.') }}</p>
      </template>
      <template v-else>
      <ShortDialog v-if="short" :section="section" @close="short = false" />
      <RandomPick v-if="rolled" :item="rolled" @close="rolled = null" @again="randomPick" />
      <AdvancedFilters v-if="advancedOpen" :rules="rules" :any="rmatch" @close="advancedOpen = false" @apply="setRules" />
      <div ref="gridEl" class="grid" :class="{ 'has-letters': marks.length, picking: picked.size > 0 }">
        <div v-if="spaceAbove" class="grid-space" :style="{ height: spaceAbove + 'px' }"></div>
        <template v-for="{ it, i } in shown" :key="it ? it.id : 'p' + i">
          <PosterCard v-if="it" :item="it" :data-i="i" :caption="sortField" pickable :picked="picked.has(i)" :picking="picked.size > 0" @pick="pick(i, $event)" @changed="refreshPicked([$event])" />
          <div v-else v-pending class="card ph" :class="{ music: section.type === 'music' }" :data-i="i"><div class="poster"></div><div class="t">&nbsp;</div><div class="s">&nbsp;</div></div>
        </template>
        <div v-if="spaceBelow" class="grid-space" :style="{ height: spaceBelow + 'px' }"></div>
      </div>
      <PickBar v-if="pickedItems.length" :items="pickedItems" :changed="refreshPicked" @clear="clearPicks" @all="pickAll" />
      <p v-if="total === 0" class="empty">{{ t('Nothing found.') }}</p>
      <div v-if="marks.length" ref="letterBox" class="letters" :class="{ scrub: !!bubble }"
        @touchstart.passive="touchStart" @touchmove="touchMove" @touchend="touchEnd" @touchcancel="scrubEnd" @contextmenu="bubble && $event.preventDefault()">
        <button v-for="m in marks" :key="m.key" :class="{ on: current === m.key }" :title="`${m.key} · ${m.size}`" @click="jump(m, true)">{{ m.key }}</button>
      </div>
      <div v-if="bubble" class="letterbubble" :style="{ top: bubbleTop + 'px' }" aria-hidden="true">{{ bubble }}</div>
      </template>
    </template>
  </div>
</template>
