<script setup lang="ts">
// Who watched, is watching, rated or put a title on their watchlist: the people's initials and a line, and on a click
// the list of it all (GET /api/items/{id}/activity; as activityRow() in the classic app). Each person decides in
// Settings → Your account whether others see theirs.
import { computed, ref, watch } from 'vue';
import { get } from '../api';
import { fmtAgo, fmtDateTime, relTime } from '../format';
import { lang, t } from '../i18n';
import Modal from './Modal.vue';

interface Person { id: number, name: string, me: boolean }
interface Entry {
  user: number, kind: 'watched' | 'watching' | 'rated' | 'watchlist', at: number, progress?: number, rating?: number,
  item: { id: number, type: string, title: string, index?: number, parentIndex?: number } | null,
}
const props = defineProps<{ id: number | string }>();
const data = ref<{ entries: Entry[], people: Person[] } | null>(null);
const open = ref(false);

watch(() => props.id, async id => {
  data.value = null; open.value = false;
  try { const a = await get<{ entries: Entry[], people: Person[] }>(`/api/items/${id}/activity`); if (id === props.id) data.value = a; } catch { /* none */ }
}, { immediate: true });

const line = computed(() => {
  const a = data.value; if (!a) return '';
  const others = a.people.filter(p => !p.me).map(p => p.name);
  const names = new Intl.ListFormat(lang.value, { type: 'conjunction' }).format(others);
  return a.people.some(p => p.me) ? (others.length ? t('Activity from you and {names}', { names }) : t('Activity from you')) : t('Activity from {names}', { names });
});
const person = (id: number): Person => data.value?.people.find(p => p.id === id) || { id, name: '?', me: false };
const initial = (p: Person) => (p.name || '?').trim().charAt(0).toUpperCase();
const hue = (p: Person) => `hsl(${(p.id * 67) % 360} 38% 52%)`;
function what(e: Entry): string {
  const p = person(e.user), name = p.name;
  switch (e.kind) {
    case 'watched': return p.me ? t('You watched it') : t('{name} watched it', { name });
    case 'watching': return p.me ? t('You are watching it ({p} %)', { p: e.progress ?? 0 }) : t('{name} is watching it ({p} %)', { name, p: e.progress ?? 0 });
    case 'rated': return p.me ? t('You rated it') : t('{name} rated it', { name });
    case 'watchlist': return p.me ? t('You put it on your watchlist') : t('{name} put it on their watchlist', { name });
  }
  return e.kind;
}
const stars = (r: number) => Math.round(r / 2);
const part = (e: Entry) => (!e.item ? '' : e.item.type === 'episode' ? `S${e.item.parentIndex ?? '?'} E${e.item.index ?? '?'} · ${e.item.title}` : e.item.title);
const when = (s: number) => (!s ? t('some time ago') : Date.now() / 1000 - s < 86400 ? fmtAgo(s, Date.now() / 1000) : relTime(s));
</script>

<template>
  <button v-if="data && data.entries.length" type="button" class="act-row" @click="open = true">
    <span class="act-faces"><span v-for="p in data.people.slice(0, 5)" :key="p.id" class="act-face" :style="{ background: hue(p) }" :title="p.name">{{ initial(p) }}</span></span>
    <span class="dim">{{ line }}</span>
  </button>
  <Modal v-if="open && data" :title="t('Activity')" @close="open = false">
    <div class="act-list">
      <div v-for="(e, i) in data.entries" :key="i" class="act-entry">
        <span class="act-face" :style="{ background: hue(person(e.user)) }">{{ initial(person(e.user)) }}</span>
        <div>
          <div>{{ what(e) }}<span v-if="e.kind === 'rated'" class="act-stars">{{ '★'.repeat(stars(e.rating || 0)) }}<span class="dim">{{ '★'.repeat(5 - stars(e.rating || 0)) }}</span></span></div>
          <div v-if="e.item" class="dim"><RouterLink :to="'/item/' + e.item.id" @click="open = false">{{ part(e) }}</RouterLink></div>
          <div class="dim act-when" :title="fmtDateTime(e.at)">{{ when(e.at) }}</div>
        </div>
      </div>
    </div>
  </Modal>
</template>
