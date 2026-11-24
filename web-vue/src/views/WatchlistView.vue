<script setup lang="ts">
// The watchlist (GET /api/watchlist): what you want to watch later, as posters, with a tab per kind, sorting
// and a search by title. The choice is kept in the address, so going back finds it as it was.
// Titles can be selected as in a library (the circle on a poster, Ctrl or Shift with a click).
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { get, list, type Item } from '../api';
import { t } from '../i18n';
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
const q = ref(str(route.query.q));
const items = ref<Item[] | null>(null);
const error = ref('');

function go(change: Record<string, string>) {
  const next: Record<string, string> = { type: type.value, sort: sort.value, q: q.value.trim(), ...change };
  router.replace({ query: Object.fromEntries(Object.entries(next).filter(([, v]) => v)) });
}
let typing = 0;
watch(q, () => { clearTimeout(typing); typing = window.setTimeout(() => go({}), 300); });

let seq = 0;
async function load() {
  const p = new URLSearchParams();
  if (type.value) p.set('type', type.value);
  if (sort.value) p.set('sort', sort.value);
  const w = str(route.query.q);
  if (w) p.set('q', w);
  const mine = ++seq;
  error.value = '';
  try {
    const r = list<Item>(await get('/api/watchlist?' + p));
    if (mine === seq) { items.value = r; lastPick = -1; }
  } catch (e) { if (mine === seq) error.value = (e as Error).message; }
}
const filtered = computed(() => !!(type.value || str(route.query.q)));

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
    <div class="lib-head">
      <h1>{{ t('Watchlist') }} <span v-if="items" class="dim count">{{ items.length }}</span></h1>
      <div class="lib-bar">
        <input v-model="q" type="search" :placeholder="t('Filter by title')" :aria-label="t('Filter by title')">
        <select :value="sort" :aria-label="t('Sort')" @change="go({ sort: ($event.target as HTMLSelectElement).value })">
          <option v-for="[v, l] in SORTS" :key="v" :value="v">{{ t(l) }}</option>
        </select>
      </div>
    </div>
    <p class="dim intro">{{ t('What you want to watch later. A movie or episode leaves the list once you have watched it, a show once every episode is watched.') }}</p>
    <div class="tabs flat">
      <button v-for="[v, l] in TABS" :key="v" :class="{ on: type === v }" @click="go({ type: v })">{{ t(l) }}</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div v-else-if="items === null" class="grid"><div v-for="n in 12" :key="n" class="card ph"><div class="poster skel"></div></div></div>
    <div v-else-if="items.length" class="grid" :class="{ picking: pickedItems.length > 0 }">
      <PosterCard v-for="(it, i) in items" :key="it.id" :item="it" pickable :picked="picked.has(it.id)" :picking="pickedItems.length > 0" @pick="pick(i, $event)" />
    </div>
    <p v-else class="empty">{{ filtered ? t('Nothing matches these filters.') : t('Your watchlist is empty. Use “Add to watchlist” on a movie or show, or in its “⋯” menu.') }}</p>
    <PickBar v-if="pickedItems.length" :items="pickedItems" on-watchlist @clear="clearPicks" @all="pickAll" @changed="load" />
  </div>
</template>
