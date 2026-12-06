<script setup lang="ts">
// An episode's page, in the tools at the right of the line above its title (as in the classic app): the episode before (across
// seasons; specials among themselves), the season's episodes to pick from (the shown one ticked), the one after.
import { nextTick, onBeforeUnmount, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { get, list, type Item } from '../api';
import { episodeNeighbours } from '../queue';
import { t } from '../i18n';
import Icon from './Icon.vue';

const props = defineProps<{ it: Item }>();
const router = useRouter();
const prev = ref<Item | null>(null), next = ref<Item | null>(null);
const code = (e: Item) => `${t('S{n}', { n: e.parentIndex || 0 })} · ${t('E{n}', { n: e.index || 0 })}`;
const stepTitle = (label: string, e: Item | null) => (e ? `${label}: ${code(e)} · ${e.title}` : label);

const go = (e: Item | null) => { if (e) router.push('/item/' + e.id); };

const open = ref(false);
const eps = ref<Item[]>([]);
const btn = ref<HTMLElement | null>(null), menu = ref<HTMLElement | null>(null);
const at = ref({ right: 0, top: 0, maxHeight: 0 });
const outside = (e: Event) => { if (!menu.value?.contains(e.target as Node) && !btn.value?.contains(e.target as Node)) close(); };
const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') { close(); btn.value?.focus(); } };
function close() {
  open.value = false;
  document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', escape); removeEventListener('resize', close);
}
async function toggle() {
  if (open.value) return close();
  const season = props.it.parentRatingKey; if (!season) return;
  eps.value = list<Item>(await get(`/library/metadata/${season}/children`).catch(() => null));
  if (!eps.value.length || !btn.value) return;
  // Below the button, its right edge at the button's, as tall as the room down to the window's edge (and scrolling).
  const b = btn.value.getBoundingClientRect();
  at.value = { right: Math.max(8, innerWidth - b.right), top: b.bottom + 4, maxHeight: Math.max(200, innerHeight - b.bottom - 12) };
  open.value = true;
  document.addEventListener('pointerdown', outside, true); document.addEventListener('keydown', escape); addEventListener('resize', close);
  await nextTick();
  const on = menu.value?.querySelector<HTMLElement>('.menu-row.on');
  on?.scrollIntoView({ block: 'center' }); on?.focus({ preventScroll: true });
}
function pick(e: Item) { close(); router.push('/item/' + e.id); }
// Arrow keys move through the list.
function arrows(e: KeyboardEvent) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  const rows = [...(menu.value?.querySelectorAll<HTMLElement>('.menu-row') || [])];
  const i = rows.indexOf(document.activeElement as HTMLElement);
  rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]?.focus();
}
onBeforeUnmount(close);
// (After the menu's parts: the first run closes it, and they must be there.)
watch(() => props.it.id, async id => {
  prev.value = next.value = null; close();
  const show = props.it.grandparentRatingKey; if (!show) return;
  const all = list<Item>(await get(`/library/metadata/${show}/allLeaves`).catch(() => null));
  if (props.it.id !== id) return;
  ({ prev: prev.value, next: next.value } = episodeNeighbours(props.it, all));
}, { immediate: true });
</script>

<template>
  <span class="ep-steps">
    <button type="button" class="ep-btn" :disabled="!prev" :title="stepTitle(t('Previous episode'), prev)" :aria-label="stepTitle(t('Previous episode'), prev)" @click="go(prev)"><Icon name="left" /></button>
    <button ref="btn" type="button" class="ep-btn ep-list" :title="t('Episodes of this season')" :aria-label="t('Episodes of this season')" aria-haspopup="menu" :aria-expanded="open" @click="toggle"><Icon name="menu" /><Icon :name="open ? 'up' : 'down'" /></button>
    <button type="button" class="ep-btn" :disabled="!next" :title="stepTitle(t('Next episode'), next)" :aria-label="stepTitle(t('Next episode'), next)" @click="go(next)"><Icon name="right" /></button>
    <div v-if="open" ref="menu" class="menu ep-menu" role="menu" :style="{ right: at.right + 'px', top: at.top + 'px', maxHeight: at.maxHeight + 'px' }" @keydown="arrows">
      <button v-for="e in eps" :key="e.id" type="button" class="menu-row" :class="{ on: e.id === it.id }" role="menuitemcheckbox" :aria-checked="e.id === it.id" @click="pick(e)">
        <span>{{ t('E{n}', { n: e.index || 0 }) }} — {{ e.title }}</span><Icon v-if="e.id === it.id" name="check" />
      </button>
    </div>
  </span>
</template>
