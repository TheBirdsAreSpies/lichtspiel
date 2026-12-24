<script lang="ts">
import type { Hub as HubT } from '../api';
import type { Coming as ComingT } from '../coming';
// The rows of the last visit, kept while the app is open: coming back to home shows them at once and
// puts the fresh ones in their place when they arrive, instead of a blank page meanwhile. They are kept in the
// browser as well (keepHome in api.ts), so the app opens with them. Per person: another sign-in starts empty.
const last: { user?: number, hubs?: HubT[], coming?: ComingT[] } = {};
</script>

<script setup lang="ts">
// Home: a banner for what to go on with, then the server's rows (GET /hubs): continue watching, the
// watchlist, coming soon (from its own address: /hubs is also read by Plex apps), recently added …
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { get, getAhead, keepHome, keptHome, list, pref, savePref, session, type Hub, type Item } from '../api';
import Modal from '../components/Modal.vue';
import ShortDialog from '../components/ShortDialog.vue';
import { loadComing, type Coming } from '../coming';
import { useFresh } from '../fresh';
import { t } from '../i18n';
import ComingRow from '../components/ComingRow.vue';
import PickBar from '../components/PickBar.vue';
import PosterRow from '../components/PosterRow.vue';
import SpotBanner, { type Spot } from '../components/SpotBanner.vue';

// The rows of the last visit (module scope: kept while the app is open), see the script above.
if (last.user !== session.me?.id) { last.user = session.me?.id; last.hubs = undefined; last.coming = undefined; }
if (!last.hubs) { const k = keptHome<{ hubs?: Hub[], coming?: Coming[] }>(); last.hubs = k?.hubs; last.coming ??= k?.coming; }
const keep = () => { if (last.hubs) keepHome({ hubs: last.hubs, coming: last.coming }); };
const hubs = ref<Hub[] | null>(last.hubs ?? null);
const error = ref('');
const coming = ref<Coming[]>(last.coming ?? []);

async function loadHubs() {
  const user = last.user;
  try {
    const h = list<Hub>(await getAhead('/hubs'), 'Hub');
    hubs.value = h; error.value = '';
    if (last.user === user) { last.hubs = h; keep(); }
  } catch (e) { if (!hubs.value) error.value = (e as Error).message; }
}
function load() {
  const user = last.user;
  if (!session.me?.kids) loadComing(30).then(r => { coming.value = r.entries; if (last.user === user) { last.coming = r.entries; keep(); } }).catch(() => {});
  loadHubs();
}
// (With titles selected the rows stay as they are.)
useFresh(load, () => !picked.value.size);
onMounted(load);
// A poster's menu changed a title (watched, unwatched …): the rows again, in place, as the classic app draws
// home again; so a title marked unwatched leaves Continue Watching at once.
const changed = () => { loadHubs(); };
// The page as each person wants it ("Customize home", kept with the account as in the classic app,
// "homeLayout"): which rows in which order, and the banner or not. Rows not known yet come at the end.
// bannerFrom: what the banner shows ("mixed": where you left off, then what is new; "new"; "watchlist";
// "random": titles not seen yet from the libraries). The app reads the same.
type BannerFrom = 'mixed' | 'new' | 'watchlist' | 'random';
const BANNER_FROM: [BannerFrom, string][] = [['mixed', 'Continue watching and what is new'], ['new', 'Only what is new'], ['watchlist', 'The watchlist'], ['random', 'At random, not seen yet']];
interface Layout { order: string[], hidden: string[], banner: boolean, bannerFrom: BannerFrom }
function readLayout(): Layout {
  let v: Partial<Layout> = {}; try { v = JSON.parse(pref('homeLayout', '{}')) || {}; } catch { /* none */ }
  const from = BANNER_FROM.some(x => x[0] === v.bannerFrom) ? v.bannerFrom! : 'mixed';
  return { order: Array.isArray(v.order) ? v.order : [], hidden: Array.isArray(v.hidden) ? v.hidden : [], banner: v.banner !== false, bannerFrom: from };
}
const layout = ref(readLayout());
// The rows: the server's, with coming soon ("upcoming") after continue watching and the watchlist.
interface RowOf { id: string, title: string, hub?: Hub }
const allRows = computed<RowOf[]>(() => {
  const all: RowOf[] = (hubs.value || []).map(h => ({ id: h.hubIdentifier, title: t(h.title), hub: h }));
  if (coming.value.length) {
    const at = all.findIndex(x => !['continueWatching', 'watchlist'].includes(x.id));
    all.splice(at < 0 ? all.length : at, 0, { id: 'upcoming', title: t('Coming Soon') });
  }
  const lay = layout.value, pos = (id: string) => { const i = lay.order.indexOf(id); return i < 0 ? lay.order.length : i; };
  return all.map((x, i) => [x, i] as const).sort((a, b) => pos(a[0].id) - pos(b[0].id) || a[1] - b[1]).map(x => x[0]);
});
const rows = computed(() => allRows.value.filter(x => !layout.value.hidden.includes(x.id)));
// With rows from the last visit: the first ones at once (the others are below the screen), then two at a time, so
// a phone does not build a few hundred cards before it shows anything.
const upTo = ref(hubs.value ? 3 : Infinity);
let more = 0;
const moreRows = () => { upTo.value += 2; if (upTo.value < rows.value.length) more = window.setTimeout(moreRows, 40); else upTo.value = Infinity; };
onMounted(() => { if (upTo.value !== Infinity) more = window.setTimeout(moreRows, 40); });
onBeforeUnmount(() => clearTimeout(more));

// ---- selecting titles, as in a library (the circle on a poster, Ctrl or Shift with a click): the bar at the
// bottom acts on them. By id: a title in two rows is selected in both. Shift takes those between in the same row,
// "Select all" the row something was selected in last.
const picked = ref(new Set<number>());
let lastPick: { row: string, id: number } | null = null;
const rowItems = (id: string) => (rows.value.find(x => x.id === id)?.hub?.Metadata || []) as Item[];
function pick(row: string, id: number, e: MouseEvent) {
  const s = new Set(picked.value), all = rowItems(row).map(x => x.id);
  const from = e.shiftKey && lastPick?.row === row ? all.indexOf(lastPick.id) : -1, to = all.indexOf(id);
  if (from >= 0) for (const x of all.slice(Math.min(from, to), Math.max(from, to) + 1)) s.add(x);
  else if (s.has(id)) s.delete(id); else s.add(id);
  lastPick = { row, id }; picked.value = s;
}
const pickedItems = computed(() => {
  const by = new Map<number, Item>();
  for (const x of rows.value) for (const it of rowItems(x.id)) if (picked.value.has(it.id) && !by.has(it.id)) by.set(it.id, it);
  return [...by.values()];
});
function clearPicks() { picked.value = new Set(); lastPick = null; }
// (The bar is done: the watchlist's row may have changed.)
function donePicking() { clearPicks(); loadHubs(); }
function pickAll() { if (lastPick) picked.value = new Set([...picked.value, ...rowItems(lastPick.row).map(x => x.id)]); }
const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && picked.value.size && !document.querySelector('.modal')) clearPicks(); };
onMounted(() => document.addEventListener('keydown', onKey));
onBeforeUnmount(() => document.removeEventListener('keydown', onKey));

// "Something short" sits on the first row it picks from (what you are watching, or the watchlist).
const shortOn = computed(() => (rows.value.find(x => x.id === 'continueWatching' || x.id === 'watchlist') || { id: '' }).id);
const short = ref(false);

// ---- customizing
const editing = ref<{ rows: { id: string, title: string, on: boolean }[], banner: boolean, bannerFrom: BannerFrom } | null>(null);
function startEdit() { editing.value = { rows: allRows.value.map(x => ({ id: x.id, title: x.title, on: !layout.value.hidden.includes(x.id) })), banner: layout.value.banner, bannerFrom: layout.value.bannerFrom }; }
function move(i: number, d: number) { const l = editing.value!.rows; [l[i], l[i + d]] = [l[i + d], l[i]]; }
function saveLayout(reset = false) {
  const e = editing.value; editing.value = null;
  const v = reset || !e ? {} : { order: e.rows.map(x => x.id), hidden: e.rows.filter(x => !x.on).map(x => x.id), banner: e.banner, bannerFrom: e.bannerFrom };
  savePref('homeLayout', JSON.stringify(v)).catch(() => {});
  layout.value = readLayout();
  loadRandom();
}

// A title not seen yet: a movie or episode not watched, a show or season with an episode not watched.
const unseen = (it: Item) => (it.type === 'show' || it.type === 'season' ? !it.leafCount || (it.viewedLeafCount || 0) < it.leafCount : !it.viewCount);
// "At random": a few titles not seen yet from each movie and TV library, asked for when the page opens.
const randomPool = ref<{ it: Item, label: string }[]>([]);
async function loadRandom() {
  if (!layout.value.banner || layout.value.bannerFrom !== 'random') { randomPool.value = []; return; }
  const secs = session.sections.filter(s => s.type === 'movie' || s.type === 'show');
  const got = await Promise.all(secs.map(s => get(`/library/sections/${s.id}/all?${new URLSearchParams({ sort: 'random:asc', start: '0', size: '4', [s.type === 'show' ? 'unwatched_leaves' : 'unwatched']: '1' })}`)
    .then(r => list<Item>(r).map(it => ({ it, label: s.title }))).catch(() => [])));
  // In turn from each library, so one big library does not fill the banner alone.
  const out: { it: Item, label: string }[] = [];
  for (let i = 0; i < 4; i++) for (const g of got) if (g[i]) out.push(g[i]);
  randomPool.value = out;
}
onMounted(loadRandom);

// The banner: what "Customize home" chose (by default where you left off first, then what is new); nothing
// seen already, except what you are in the middle of; one title per show; at most five (as in the app).
// A choice that has nothing to show falls back to the default.
const spots = computed<Spot[]>(() => {
  if (!layout.value.banner) return [];
  const all = hubs.value || [];
  const label = (it: Item) => { const hub = all.find(h => (h.Metadata || []).includes(it)); return hub ? t(hub.title) : ''; };
  const of = (id: string, n: number) => (((all.find(h => h.hubIdentifier === id) || {}).Metadata || []) as Item[]).filter(unseen).slice(0, n).map(it => ({ it, label: label(it) }));
  const fresh = () => [...of('recentlyAddedMovies', 4), ...of('recentlyAddedEpisodes', 3)];
  const mixed = () => {
    const started = (((all.find(h => h.hubIdentifier === 'continueWatching') || {}).Metadata || []) as Item[]).slice(0, 2).map(it => ({ it, label: label(it) }));
    const p = [...started, ...fresh()];
    // Nothing new and nothing started: whatever the other rows hold that is not seen yet.
    if (!p.length) for (const h of all) p.push(...((h.Metadata || []) as Item[]).filter(unseen).slice(0, 3).map(it => ({ it, label: t(h.title) })));
    return p;
  };
  const from = layout.value.bannerFrom;
  let pool = from === 'new' ? fresh() : from === 'watchlist' ? of('watchlist', 8) : from === 'random' ? randomPool.value : mixed();
  if (!pool.length) pool = mixed();
  const seen = new Set<string>(), out: Spot[] = [];
  for (const { it, label: l } of pool) {
    if (!it || it.missing || !['movie', 'show', 'season', 'episode'].includes(it.type)) continue;
    const key = String(it.grandparentRatingKey || (it.type === 'season' ? it.parentRatingKey : null) || it.id);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ it, label: l });
    if (out.length >= 5) break;
  }
  return out;
});
</script>

<template>
  <div>
    <p v-if="error" class="err">{{ error }}</p>
    <template v-else-if="hubs === null">
      <div class="spot skel"></div>
      <div v-for="n in 2" :key="n" class="row"><div class="skel line"></div><div class="strip"><div v-for="m in 8" :key="m" class="card ph"><div class="poster skel"></div></div></div></div>
    </template>
    <template v-else>
      <div v-if="!session.sections.length" class="empty">
        <h1>{{ t('Welcome') }}</h1>
        <p>{{ session.me?.admin ? t('No libraries yet. Add your movie and TV show folders to get started.') : t('The owner has not shared any libraries with you yet.') }}</p>
        <RouterLink v-if="session.me?.admin" to="/libraries" class="btn primary">{{ t('Add a library') }}</RouterLink>
      </div>
      <SpotBanner v-if="spots.length" :spots="spots" />
      <h1 v-if="!spots.length && session.sections.length">{{ t('Home') }}</h1>
      <template v-for="x in rows.slice(0, upTo)" :key="x.id">
        <ComingRow v-if="!x.hub" :entries="coming" />
        <PosterRow v-else :title="x.title" :items="x.hub.Metadata || []" :cont="x.id === 'continueWatching'" :picked="picked" @pick="(id, e) => pick(x.id, id, e)" @changed="changed">
          <template v-if="x.id === shortOn" #head><button class="small h2btn" @click="short = true">{{ t('⏱ Something short') }}</button></template>
        </PosterRow>
      </template>
      <p v-if="hubs.length && !rows.length" class="empty">{{ t('All rows are hidden.') }}</p>
      <div v-if="allRows.length" class="home-edit"><button class="small" @click="startEdit">{{ t('Customize home') }}</button></div>
      <PickBar v-if="pickedItems.length" :items="pickedItems" :changed="changed" @clear="donePicking" @all="pickAll" />
      <ShortDialog v-if="short" @close="short = false" />
      <Modal v-if="editing" :title="t('Customize home')" @close="editing = null">
        <div><label class="chk gap"><input v-model="editing.banner" type="checkbox"> {{ t('Banner at the top') }}</label></div>
        <div v-if="editing.banner" class="form home-banner">
          <label for="home-banner-from">{{ t('The banner shows') }}</label>
          <select id="home-banner-from" v-model="editing.bannerFrom"><option v-for="[v, l] in BANNER_FROM" :key="v" :value="v">{{ t(l) }}</option></select>
        </div>
        <div class="dim">{{ t('Rows') }}</div>
        <div class="home-rows">
          <div v-for="(x, i) in editing.rows" :key="x.id" class="li">
            <label class="chk grow"><input v-model="x.on" type="checkbox"> {{ x.title }}</label>
            <button class="small" :title="t('Move up')" :aria-label="t('Move up')" :disabled="i === 0" @click="move(i, -1)">▲</button>
            <button class="small" :title="t('Move down')" :aria-label="t('Move down')" :disabled="i === editing.rows.length - 1" @click="move(i, 1)">▼</button>
          </div>
        </div>
        <template #actions>
          <button class="primary" @click="saveLayout()">{{ t('Save') }}</button>
          <button @click="saveLayout(true)">{{ t('Reset') }}</button>
          <button @click="editing = null">{{ t('Cancel') }}</button>
        </template>
      </Modal>
      <p v-if="!hubs.length && session.sections.length" class="empty">{{ t('Nothing here yet. Libraries are still being scanned, or they are empty.') }}</p>
    </template>
  </div>
</template>
