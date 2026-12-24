<script setup lang="ts">
// One playlist: play all or shuffled, rename, show on home, share, delete; its titles as a list, loaded
// page by page as the library's (paged.ts: every title has its place at once, so the scroll bar is right;
// a smart playlist can hold thousands of episodes), with sorting and filters (the library's
// filter panel, counted within the playlist: ?f.genre=Drama). In a normal
// playlist in its own order, the titles move up and down and come out again. A smart playlist's rules are
// edited here too (SmartEditor). Titles can be selected as in a library (the circle on a poster or before a row,
// Ctrl or Shift with a click); the bar at the bottom acts on them, in a normal playlist also taking them out.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { api, get, list, picture, type Item, type Playlist } from '../api';
import { fmtDur, fmtTime, kindName, plTitle, resumeAt } from '../format';
import { t } from '../i18n';
import { chipLabel, fromQuery } from '../filters';
import { playAll, smartShuffle } from '../queue';
import PosterCard from '../components/PosterCard.vue';
import AskDialog from '../components/AskDialog.vue';
import Icon from '../components/Icon.vue';
import Modal from '../components/Modal.vue';
import SmartEditor from '../components/SmartEditor.vue';
import FilterButton from '../components/FilterButton.vue';
import ShortDialog from '../components/ShortDialog.vue';
import PickBar from '../components/PickBar.vue';
import { usePaged } from '../paged';
import Skeleton from '../components/Skeleton.vue';

const props = defineProps<{ id: string }>();
const route = useRoute();
const router = useRouter();
const PAGE = 100;
const SORTS: [string, string][] = [['title', 'Title'], ['year:desc', 'Year (newest)'], ['year', 'Year (oldest)'], ['added_at:desc', 'Recently added'],
  ['rating:desc', 'Rating'], ['duration:desc', 'Length'], ['last_viewed_at:desc', 'Recently watched'], ['view_count:desc', 'Most watched'],
  ['random', 'Random'], ['episode_order', 'Show, season, episode']];

const KINDS: [string, string][] = [['', 'All'], ['movie', 'Movies'], ['episode', 'Episodes']];
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const sort = computed(() => str(route.query.sort));
const type = computed(() => str(route.query.type));
const q = ref(str(route.query.q));
const active = computed(() => fromQuery(route.query));
const filtered = computed(() => Object.keys(active.value).length > 0);
const pl = ref<Playlist | null>(null);
const error = ref('');
const renaming = ref(false);
const deleting = ref(false);
const removing = ref<Item | null>(null);

const manual = computed(() => !!pl.value && pl.value.kind === 'manual');
const editable = computed(() => !!pl.value && !!pl.value.editable);
// Moving only makes sense in the playlist's own order with nothing left out.
const reorder = computed(() => manual.value && editable.value && !sort.value && !type.value && !str(route.query.q) && !filtered.value);

function go(change: Record<string, string>) {
  const kept = Object.fromEntries(Object.entries(active.value).map(([f, v]) => ['f.' + f, v]));
  const next: Record<string, string> = { sort: sort.value, type: type.value, q: q.value.trim(), ...kept, ...change };
  router.replace({ query: Object.fromEntries(Object.entries(next).filter(([, v]) => v)) });
}
let typing = 0;
const setFilter = (f: string, v: string) => go({ ['f.' + f]: v });
const clearFilters = () => go(Object.fromEntries(Object.keys(active.value).map(f => ['f.' + f, ''])));
watch(q, () => { clearTimeout(typing); typing = window.setTimeout(() => go({}), 300); });

/** The filters as a query (the list and the filter panel's counts use it). */
function filterParams() {
  const p = new URLSearchParams();
  if (type.value) p.set('kind', type.value);
  for (const [f, v] of Object.entries(active.value)) p.set(f, v);
  const w = str(route.query.q);
  if (w) p.set('q', w);
  return p;
}
// The menu takes the kind as ?type= (which filters it offers); ?kind= would only narrow its counts.
const filtersUrl = computed(() => {
  const p = filterParams();
  if (type.value) { p.delete('kind'); p.set('type', type.value); }
  return `/playlists/${props.id}/filters?${p}`;
});
function itemsUrl(start?: number) {
  const p = filterParams();
  if (sort.value) p.set('sort', sort.value);
  if (start !== undefined) { p.set('start', String(start)); p.set('size', String(PAGE)); }
  return `/playlists/${props.id}/items?${p}`;
}
async function loadPlaylist() {
  try { pl.value = list<Playlist>(await get('/playlists/' + props.id))[0] || null; if (!pl.value) error.value = t('Not found'); } catch (e) { error.value = (e as Error).message; }
}
// Every title has its place from the first page on (null until its page is in); the empty places near the
// screen load their page.
const { items, total, loadPage, reset, removeAt, vPending } = usePaged({ url: itemsUrl, size: PAGE, error: m => { error.value = m; } });
const loading = computed(() => total.value === null && !error.value);
function restart() { clearPicks(); reset(); error.value = ''; loadPage(0); }
watch(() => route.query, restart);
const reload = () => { loadPlaylist(); restart(); };
const editingRules = ref(false);
const short = ref(false);

onMounted(async () => { await loadPlaylist(); loadPage(0); });
onBeforeUnmount(() => window.removeEventListener('keydown', onKey));

// What is selected, by id: a title that left the list is not selected any more.
const picked = ref(new Set<number>());
let lastPick = -1;
function pick(i: number, e: { shiftKey: boolean }) {
  const all = items.value, s = new Set(picked.value), it = all[i];
  if (!it) return;
  if (e.shiftKey && lastPick >= 0) { for (let k = Math.min(lastPick, i); k <= Math.max(lastPick, i); k++) { const x = all[k]; if (x) s.add(x.id); } }
  else if (s.has(it.id)) s.delete(it.id); else s.add(it.id);
  lastPick = i; picked.value = s;
}
const loaded = computed(() => items.value.filter((x): x is Item => !!x));
const pickedItems = computed(() => loaded.value.filter(x => picked.value.has(x.id)));
function clearPicks() { picked.value = new Set(); lastPick = -1; }
// (The titles loaded so far, as in a library.)
const pickAll = () => { picked.value = new Set(loaded.value.map(x => x.id)); };
// In the list: Ctrl or Shift with a click on a row's title selects it (on a touch screen a tap while something is).
const picks = (e: MouseEvent) => e.ctrlKey || e.metaKey || e.shiftKey || (pickedItems.value.length > 0 && matchMedia('(hover: none)').matches);
function rowClick(e: MouseEvent, i: number) { if (picks(e)) { e.preventDefault(); e.stopPropagation(); pick(i, e); } }
const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && pickedItems.value.length && !document.querySelector('.modal')) clearPicks(); };
onMounted(() => window.addEventListener('keydown', onKey));
/** Titles that changed (watched, edited): read again where they are, so the list stays where it was; none
 * given: the whole list. */
async function refresh(ids: number[]) {
  if (!ids.length) { reload(); return; }
  for (const id of ids) {
    const i = items.value.findIndex(x => x && x.id === id);
    if (i < 0) continue;
    try { const fresh = list<Item>(await get('/library/metadata/' + id))[0]; if (fresh) items.value.splice(i, 1, { ...items.value[i]!, ...fresh }); } catch { /* keep it */ }
  }
}
/** Titles gone from the playlist: taken out where they are, so the list stays where it was. */
function dropped(ids: number[]) {
  for (const id of ids) removeAt(items.value.findIndex(x => x && x.id === id));
  lastPick = -1;
  loadPlaylist(); // its count and length
}
// Taken out of the playlist from the bar at the bottom.
async function takeOut(list: Item[]) {
  const done: number[] = [];
  try { await Promise.all(list.map(it => api('DELETE', `/playlists/${props.id}/items/${it.id}`).then(() => done.push(it.id)))); } finally { dropped(done); }
}

// "Play all" and "Shuffle" take the whole playlist as it is filtered, not only the rows loaded so far.
async function playEvery(shuffle: boolean) {
  try {
    let all = list<Item>(await get(itemsUrl()));
    if (shuffle) all = smartShuffle(all);
    playAll(router, all);
  } catch (e) { error.value = (e as Error).message; }
}
// ▶ on a row plays on with the rows after it, also those not loaded yet (asked from the server).
async function playFrom(i: number) {
  try {
    const p = new URL(itemsUrl(i), location.origin);
    p.searchParams.set('size', String(Math.max(1, (total.value || 0) - i)));
    playAll(router, list<Item>(await get(p.pathname + p.search)));
  } catch (e) { error.value = (e as Error).message; }
}
// "Show as": a list or posters, kept in this browser (the classic app's key).
const posters = ref((() => { try { return localStorage.getItem('playlistView') === 'grid'; } catch { return false; } })());
function setView(v: string) { posters.value = v === 'grid'; try { localStorage.setItem('playlistView', v); } catch { /* none */ } }

async function act(f: () => Promise<unknown>) {
  try { await f(); } catch (e) { error.value = (e as Error).message; }
}
const rename = (name: string | null) => { renaming.value = false; if (name) act(async () => { await api('PUT', '/playlists/' + props.id, { title: name }); await loadPlaylist(); }); };
const togglePin = () => act(async () => { await api('PUT', '/playlists/' + props.id, { pinned: !pl.value!.pinned }); await loadPlaylist(); });
const toggleShare = () => act(async () => { await api('PUT', '/playlists/' + props.id, { shared: !pl.value!.shared }); await loadPlaylist(); });
const copy = () => act(async () => { const r = await api<{ id: number }>('POST', `/playlists/${props.id}/copy`, {}); router.push('/playlist/' + r.id); });
const remove = () => act(async () => { deleting.value = false; await api('DELETE', '/playlists/' + props.id); router.push('/playlists'); });
const removeItem = (it: Item) => act(async () => { removing.value = null; await api('DELETE', `/playlists/${props.id}/items/${it.id}`); dropped([it.id]); });
function move(i: number, dir: number) {
  const list = items.value, target = i + dir;
  if (target < 0 || target >= list.length) return;
  const me = list[i], next = list[target], before = target > 0 ? list[target - 1] : null;
  // (The neighbours of a title on the screen are loaded; one that is not yet waits for its page.)
  if (!me || (dir > 0 ? !next : target > 0 && !before)) return;
  const after = dir < 0 ? (before ? before.id : 0) : next!.id;
  act(async () => {
    await api('PUT', `/playlists/${props.id}/items/${me.id}/move?after=${after}`);
    const [it] = list.splice(i, 1); list.splice(target, 0, it);
  });
}

const thumb = (it: Item) => picture(it.squareThumb || (it.type === 'episode' && it.grandparentThumb ? it.grandparentThumb : it.thumb), 120);
const rowTitle = (it: Item) => (it.type === 'episode' ? `${it.grandparentTitle} · ${t('S{n}', { n: it.parentIndex || 0 })}${t('E{n}', { n: it.index || 0 })} ${it.title}`
  : it.type === 'track' ? `${it.grandparentTitle || ''} · ${it.title}` : it.title);
const rowInfo = (it: Item) => [it.type === 'track' ? it.parentTitle : null, it.year, fmtDur(it.duration), it.viewCount ? t('✓ watched') : '',
  resumeAt(it) ? t('stopped at {time}', { time: fmtTime(resumeAt(it)) }) : ''].filter(Boolean).join(' · ');
</script>

<template>
  <div>
    <p v-if="error" class="err">{{ error }}</p>
    <template v-if="pl">
      <div class="crumbs dim"><RouterLink to="/playlists">{{ t('Playlists') }}</RouterLink> ›</div>
      <h1>{{ plTitle(pl) }} <span class="tag" :class="pl.kind">{{ kindName(pl.kind) }}</span></h1>
      <p v-if="pl.summary" class="dim">{{ pl.default ? t(pl.summary) : pl.summary }}</p>
      <div class="actions">
        <button class="primary" :disabled="!pl.leafCount" @click="playEvery(false)">{{ t('▶ Play all') }}</button>
        <button :disabled="!pl.leafCount" :title="t('Random order; the same show or artist does not come twice in a row while others are left')" @click="playEvery(true)"><Icon name="shuffle" />{{ t('Shuffle') }}</button>
        <button :disabled="!pl.leafCount" :title="t('What in this playlist is not watched yet and fits into the time you have')" @click="short = true">{{ t('⏱ Something short') }}</button>
        <button v-if="editable" @click="renaming = true">{{ t('Rename') }}</button>
        <button v-if="editable" @click="togglePin">{{ pl.pinned ? t('Remove from home') : t('Show on home') }}</button>
        <button v-if="editable && !pl.default" @click="toggleShare">{{ pl.shared ? t('Stop sharing') : t('Share with everyone') }}</button>
        <button v-if="pl.smart" @click="copy">{{ t('Save as normal playlist') }}</button>
        <button v-if="pl.smart && editable" @click="editingRules = true">{{ t('Edit rules') }}</button>
        <button v-if="editable && !pl.default" class="danger" @click="deleting = true">{{ t('Delete') }}</button>
      </div>
      <div class="bar-tools">
        <!-- The kind as tabs (as on the watchlist): it decides which filters the menu offers, so it stands before it. -->
        <div class="tabs flat" role="tablist" :aria-label="t('Kind')">
          <button v-for="[v, l] in KINDS" :key="v" role="tab" :aria-selected="type === v" :class="{ on: type === v }" @click="go({ type: v })">{{ t(l) }}</button>
        </div>
        <FilterButton :url="filtersUrl" :active="active" remember-key="vue-libFilter:playlist" @set="setFilter" />
        <select :value="sort" :aria-label="t('Sort')" @change="go({ sort: ($event.target as HTMLSelectElement).value })">
          <option value="">{{ manual ? t('Playlist order') : t('Rule order') }}</option>
          <option v-for="[v, l] in SORTS" :key="v" :value="v">{{ t(l) }}</option>
        </select>
        <input v-model="q" type="search" :placeholder="t('Filter by title')" :aria-label="t('Filter by title')">
        <select :value="posters ? 'grid' : 'list'" :title="t('Show as')" :aria-label="t('Show as')" @change="setView(($event.target as HTMLSelectElement).value)">
          <option value="list">{{ t('List') }}</option><option value="grid">{{ t('Posters') }}</option>
        </select>
        <span class="grow"></span>
        <span v-if="total !== null" class="dim">{{ t('{shown} of {all} items · {length}', { shown: total, all: pl.leafCount, length: fmtDur(pl.duration) }) }}</span>
      </div>
      <div v-if="filtered" class="chips">
        <button v-for="(v, f) in active" :key="f" class="chip" :title="t('Remove this filter')" @click="setFilter(String(f), '')">{{ chipLabel(String(f), v) }} <span aria-hidden="true">×</span></button>
        <button v-if="Object.keys(active).length > 1" class="linkbtn" @click="clearFilters">{{ t('Clear filters') }}</button>
      </div>
      <div v-if="posters" class="grid" :class="{ picking: pickedItems.length > 0 }">
        <template v-for="(it, i) in items" :key="it ? it.id : 'p' + i">
        <div v-if="it">
          <PosterCard :item="it" pickable :picked="picked.has(it.id)" :picking="pickedItems.length > 0" @pick="pick(i, $event)" @changed="refresh([$event])" />
          <div v-if="reorder || (manual && editable)" class="pl-tools">
            <template v-if="reorder">
              <button class="small" :disabled="i === 0" :title="t('Move up')" :aria-label="t('Move up')" @click="move(i, -1)">←</button>
              <button class="small" :disabled="i === items.length - 1" :title="t('Move down')" :aria-label="t('Move down')" @click="move(i, 1)">→</button>
            </template>
            <button v-if="manual && editable" class="small danger" @click="removing = it">{{ t('Remove') }}</button>
          </div>
        </div>
        <div v-else v-pending class="card ph" :data-i="i"><div class="poster"></div><div class="t">&nbsp;</div><div class="s">&nbsp;</div></div>
        </template>
      </div>
      <div v-else class="episodes" :class="{ picking: pickedItems.length > 0 }">
        <template v-for="(it, i) in items" :key="it ? it.id : 'p' + i">
        <div v-if="it" class="ep li" :class="{ picked: picked.has(it.id) }" @click.capture="rowClick($event, i)">
          <span class="li-pick" role="checkbox" :aria-checked="picked.has(it.id)" :title="t('Select')" :aria-label="t('Select')" @click.stop="pick(i, $event)"></span>
          <RouterLink :to="'/item/' + it.id" class="li-thumb"><img v-if="thumb(it)" :src="thumb(it)" loading="lazy" alt=""></RouterLink>
          <div class="grow">
            <RouterLink :to="'/item/' + it.id"><b>{{ rowTitle(it) }}</b></RouterLink>
            <div class="dim">{{ rowInfo(it) }}</div>
          </div>
          <template v-if="reorder">
            <button class="iconbtn" :disabled="i === 0" :title="t('Move up')" :aria-label="t('Move up')" @click="move(i, -1)"><Icon name="up" /></button>
            <button class="iconbtn" :disabled="i === items.length - 1" :title="t('Move down')" :aria-label="t('Move down')" @click="move(i, 1)"><Icon name="down" /></button>
          </template>
          <button v-if="manual && editable" class="iconbtn" :title="t('Remove')" :aria-label="t('Remove')" @click="removing = it"><Icon name="close" /></button>
          <button class="iconbtn round" :aria-label="t('Play')" @click="playFrom(i)"><Icon name="play" /></button>
        </div>
        <!-- An empty row as high as a real one (the same parts), so the scroll bar is right before it loads. -->
        <div v-else v-pending class="ep li ph-row" :data-i="i" aria-hidden="true">
          <span class="li-pick"></span><span class="li-thumb"></span>
          <div class="grow"><b class="ph-text">&nbsp;</b><div class="dim">&nbsp;</div></div>
          <span class="iconbtn round"></span>
        </div>
        </template>
        <Skeleton v-if="loading" :n="6" />
      </div>
      <p v-if="total === 0" class="empty">{{ manual && !(type || route.query.q || filtered) ? t('Empty. Open a movie or episode and use "Add to playlist".') : t('Nothing matches these rules right now.') }}</p>
      <PickBar v-if="pickedItems.length" :items="pickedItems" :changed="refresh" :take-out="manual && editable ? takeOut : undefined" @clear="clearPicks" @all="pickAll" />
      <AskDialog v-if="renaming" :title="t('New name')" :value="plTitle(pl)" @done="rename" />
      <ShortDialog v-if="short" :playlist="{ id: pl.id, title: plTitle(pl) }" @close="short = false" />
      <SmartEditor v-if="editingRules" :pl="pl" @close="editingRules = false" @saved="reload" />
      <Modal v-if="removing" :title="t('Remove “{title}” from this playlist?', { title: removing.title })" @close="removing = null">
        <template #actions>
          <button class="danger" @click="removeItem(removing)">{{ t('Remove') }}</button>
          <button @click="removing = null">{{ t('Cancel') }}</button>
        </template>
      </Modal>
      <Modal v-if="deleting" :title="t('Delete this playlist?')" @close="deleting = false">
        <p>{{ plTitle(pl) }}</p>
        <template #actions>
          <button class="danger" @click="remove">{{ t('Delete') }}</button>
          <button @click="deleting = false">{{ t('Cancel') }}</button>
        </template>
      </Modal>
    </template>
  </div>
</template>
