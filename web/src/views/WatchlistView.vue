<script setup lang="ts">
// The watchlist (GET /api/watchlist): what you want to watch later, as posters, with a tab per kind, sorting, a
// search by title and the filters of a library. The choice is kept in the address, so going back finds it as it was.
// Titles can be selected as in a library (the circle on a poster, Ctrl or Shift with a click).
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { get, list, type Item } from '../api';
import { CARD, cardSize, setCardSize } from '../cardSize';
import { chipLabel, fromQuery, type Rule } from '../filters';
import { t } from '../i18n';
import AdvancedFilters from '../components/AdvancedFilters.vue';
import FilterButton from '../components/FilterButton.vue';
import PickBar from '../components/PickBar.vue';
import PosterCard from '../components/PosterCard.vue';

const route = useRoute();
const router = useRouter();
const TABS: [string, string][] = [['', 'All'], ['movie', 'Movies'], ['show', 'Shows'], ['episode', 'Episodes']];
const SORTS: [string, string][] = [['', 'Added to the watchlist (newest)'], ['oldest', 'Added to the watchlist (oldest)'], ['title', 'Title'],
  ['year', 'Year'], ['rating', 'Rating'], ['added_at', 'Added to the library']];

const str = (v: unknown) => (typeof v === 'string' ? v : '');
const type = computed(() => str(route.query.type));
const sort = computed(() => str(route.query.sort));
const from = computed(() => str(route.query.from));
const to = computed(() => str(route.query.to));
const active = computed(() => fromQuery(route.query));
const rulesText = computed(() => str(route.query.rules));
const rmatch = computed(() => route.query.rmatch === 'any');
const rules = computed<Rule[]>(() => { try { return rulesText.value ? JSON.parse(rulesText.value) : []; } catch { return []; } });
const advancedOpen = ref(false);
const moreOpen = ref(!!(from.value || to.value));
const q = ref(str(route.query.q));
const items = ref<Item[] | null>(null);
const error = ref('');

/** Changes the address; an empty value takes its part off. */
function go(change: Record<string, string>) {
  const next: Record<string, string> = {};
  for (const [k, v] of Object.entries({ ...route.query, q: q.value.trim(), ...change })) if (typeof v === 'string' && v) next[k] = v;
  router.replace({ query: next });
}
const value = (e: Event) => (e.target as HTMLInputElement | HTMLSelectElement).value.trim();
const setFilter = (f: string, v: string) => go({ ['f.' + f]: v });
function setRules(list: Rule[], any: boolean) {
  advancedOpen.value = false;
  go({ rules: list.length ? JSON.stringify(list) : '', rmatch: list.length && any ? 'any' : '' });
}
const clearFilters = () => go({ ...Object.fromEntries(Object.keys(active.value).map(f => ['f.' + f, ''])), rules: '', rmatch: '', from: '', to: '' });
let typing = 0;
watch(q, () => { clearTimeout(typing); typing = window.setTimeout(() => go({}), 300); });

let seq = 0;
/** The filters as a query (the list and the filter panel's counts use it). */
function filterParams() {
  const p = new URLSearchParams();
  for (const [f, v] of Object.entries(active.value)) p.set(f, v);
  if (type.value) p.set('type', type.value);
  if (from.value) p.set('year>', from.value);
  if (to.value) p.set('year<', to.value);
  if (rules.value.length) { p.set('rules', rulesText.value); if (rmatch.value) p.set('rmatch', 'any'); }
  const w = str(route.query.q);
  if (w) p.set('q', w);
  return p;
}
const filtersUrl = computed(() => '/api/watchlist/filters?includeAdvanced=1&' + filterParams());
async function load() {
  const p = filterParams();
  if (sort.value) p.set('sort', sort.value);
  const mine = ++seq;
  error.value = '';
  try {
    const r = list<Item>(await get('/api/watchlist?' + p));
    if (mine === seq) { items.value = r; lastPick = -1; }
  } catch (e) { if (mine === seq) error.value = (e as Error).message; }
}
const filtered = computed(() => !!(type.value || str(route.query.q) || from.value || to.value || rules.value.length || Object.keys(active.value).length));

// What is selected, by id: a title that left the list is not selected any more.
const picked = ref(new Set<number>());
let lastPick = -1;
function pick(i: number, e: MouseEvent) {
  const all = items.value || [], s = new Set(picked.value), id = all[i].id;
  if (e.shiftKey && lastPick >= 0) { for (let k = Math.min(lastPick, i); k <= Math.max(lastPick, i); k++) s.add(all[k].id); }
  else if (s.has(id)) s.delete(id); else s.add(id);
  lastPick = i; picked.value = s;
}
const pickedItems = computed(() => (items.value || []).filter(x => picked.value.has(x.id)));
function clearPicks() { picked.value = new Set(); lastPick = -1; }
const pickAll = () => { picked.value = new Set((items.value || []).map(x => x.id)); };
const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') clearPicks(); };
onMounted(() => window.addEventListener('keydown', onKey));
onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
watch(() => route.query, () => { clearPicks(); load(); }, { immediate: true });
</script>

<template>
  <div>
    <h1>{{ t('Watchlist') }}</h1>
    <p class="dim intro">{{ t('What you want to watch later. A movie or episode leaves the list once you have watched it, a show once every episode is watched.') }}</p>
    <div class="bar-tools wl-tools" :class="{ open: moreOpen }">
      <div class="tabs flat">
        <button v-for="[v, l] in TABS" :key="v" :class="{ on: type === v }" @click="go({ type: v })">{{ t(l) }}</button>
      </div>
      <span class="grow"></span>
      <FilterButton :url="filtersUrl" :active="active" remember-key="vue-libFilter:watchlist" :advanced="rules.length" @set="setFilter" @advanced="advancedOpen = true" />
      <button class="toolsmore" :class="{ on: from || to || q }" :aria-expanded="moreOpen" @click="moreOpen = !moreOpen">{{ t('More') }} {{ moreOpen ? '▴' : '▾' }}</button>
      <input :value="from" type="number" min="1800" max="2200" class="year opt" :placeholder="t('Year from')" :aria-label="t('Year from')" @change="go({ from: value($event) })">
      <input :value="to" type="number" min="1800" max="2200" class="year opt" :placeholder="t('Year to')" :aria-label="t('Year to')" @change="go({ to: value($event) })">
      <input v-model="q" type="search" class="title-q opt" :placeholder="t('Filter by title')" :aria-label="t('Filter by title')">
      <span v-if="items" class="count">{{ items.length === 1 ? t('1 item') : t('{n} items', { n: items.length }) }}</span>
      <select :value="sort" :aria-label="t('Sort')" :title="t('Sort')" @change="go({ sort: value($event) })">
        <option v-for="[v, l] in SORTS" :key="v" :value="v">{{ t(l) }}</option>
      </select>
      <label class="size" :title="t('Poster size')">
        <span class="dim small-mark">▮</span>
        <input type="range" :min="CARD.min" :max="CARD.max" step="10" :value="cardSize" :aria-label="t('Poster size')" @input="setCardSize(Number(($event.target as HTMLInputElement).value))">
        <span class="dim big-mark">▮</span>
      </label>
    </div>
    <div v-if="Object.keys(active).length || rules.length" class="chips">
      <button v-for="(v, f) in active" :key="f" class="chip" :title="t('Remove this filter')" @click="setFilter(String(f), '')">{{ chipLabel(String(f), v) }} <span aria-hidden="true">×</span></button>
      <button v-if="rules.length" class="chip" :title="t('Advanced filters')" @click="advancedOpen = true">{{ t('Advanced filters ({n})', { n: rules.length }) }}</button>
      <button v-if="Object.keys(active).length + (rules.length ? 1 : 0) > 1" class="linkbtn" @click="clearFilters">{{ t('Clear filters') }}</button>
    </div>
    <AdvancedFilters v-if="advancedOpen" :rules="rules" :any="rmatch" @close="advancedOpen = false" @apply="setRules" />
    <p v-if="error" class="err">{{ error }}</p>
    <div v-else-if="items === null" class="grid"><div v-for="n in 12" :key="n" class="card ph"><div class="poster skel"></div></div></div>
    <div v-else-if="items.length" class="grid" :class="{ picking: pickedItems.length > 0 }">
      <PosterCard v-for="(it, i) in items" :key="it.id" :item="it" pickable :picked="picked.has(it.id)" :picking="pickedItems.length > 0" @pick="pick(i, $event)" @changed="load" />
    </div>
    <p v-else class="empty">{{ filtered ? t('Nothing matches these filters.') : t('Your watchlist is empty. Use “Add to watchlist” on a movie or show, or in its “⋯” menu.') }}</p>
    <PickBar v-if="pickedItems.length" :items="pickedItems" on-watchlist :changed="load" @clear="clearPicks" @all="pickAll" />
  </div>
</template>
