<script setup lang="ts">
// A movie's or episode's page, under its buttons (as in the classic app): the sound and subtitles it plays with,
// to choose. The choice holds for the whole movie or show and is kept on the server (tracks.ts), so the classic
// web app and the app use it too.
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import type { Item, Stream, Subtitle } from '../api';
import { t } from '../i18n';
import { audioCode, audioName, chooseTracks, rememberTracks, subCode, subName } from '../tracks';
import Icon from './Icon.vue';

const props = defineProps<{ it: Item }>();
const media = computed(() => props.it.Media?.[0]);
const auds = computed<Stream[]>(() => (media.value?.streams || []).filter(s => s.kind === 'audio'));
const subs = computed<Subtitle[]>(() => media.value?.subtitles || []);
// Drawn again after a choice (trackPick is changed on the item itself).
const rev = ref(0);
const now = computed(() => { void rev.value; return chooseTracks(props.it); });

type Row = { label: string, on: boolean, off?: boolean, run: () => void };
const open = ref<'audio' | 'sub' | ''>('');
const rows = computed<Row[]>(() => open.value === 'audio'
  ? auds.value.map((a, i) => ({ label: audioName(a), on: i === now.value.audio, off: !audioCode(a), run: () => rememberTracks(props.it, { audio: audioCode(a) }) }))
  : [{ label: t('None'), on: now.value.sub < 0, run: () => rememberTracks(props.it, { subtitle: 'off' }) },
    ...subs.value.map((s, i) => ({ label: subName(s, i), on: i === now.value.sub, off: !s.language, run: () => rememberTracks(props.it, { subtitle: subCode(s) }) }))]);
const audBtn = ref<HTMLElement | null>(null), subBtn = ref<HTMLElement | null>(null), menu = ref<HTMLElement | null>(null);
const at = ref({ left: 0, top: 0, maxHeight: 0 });
const outside = (e: Event) => { if (!menu.value?.contains(e.target as Node) && !audBtn.value?.contains(e.target as Node) && !subBtn.value?.contains(e.target as Node)) close(); };
const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
function close() {
  open.value = '';
  document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', escape); removeEventListener('resize', close); removeEventListener('scroll', close);
}
async function toggle(which: 'audio' | 'sub') {
  if (open.value === which) return close();
  close();
  const b = (which === 'audio' ? audBtn.value : subBtn.value)!.getBoundingClientRect();
  at.value = { left: Math.max(8, b.left), top: b.bottom + 4, maxHeight: Math.max(160, innerHeight - b.bottom - 12) };
  open.value = which;
  document.addEventListener('pointerdown', outside, true); document.addEventListener('keydown', escape); addEventListener('resize', close); addEventListener('scroll', close, { passive: true });
  await nextTick();
  (menu.value?.querySelector<HTMLElement>('.menu-row.on') || menu.value?.querySelector<HTMLElement>('.menu-row'))?.focus({ preventScroll: true });
}
function pick(r: Row) { close(); r.run(); rev.value++; }
function arrows(e: KeyboardEvent) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  const list = [...(menu.value?.querySelectorAll<HTMLElement>('.menu-row:not([disabled])') || [])];
  const i = list.indexOf(document.activeElement as HTMLElement);
  list[Math.max(0, Math.min(list.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]?.focus();
}
onBeforeUnmount(close);
</script>

<template>
  <div v-if="media?.streams && (auds.length || subs.length)" class="kv tracks">
    <template v-if="auds.length">
      <div class="dim">{{ t('Audio') }}</div>
      <div><button ref="audBtn" type="button" class="track-pick" aria-haspopup="menu" :aria-expanded="open === 'audio'" @click="toggle('audio')">{{ auds[now.audio] ? audioName(auds[now.audio]) : '–' }}<Icon name="down" /></button></div>
    </template>
    <div class="dim">{{ t('Subtitles') }}</div>
    <div><button ref="subBtn" type="button" class="track-pick" aria-haspopup="menu" :aria-expanded="open === 'sub'" @click="toggle('sub')">{{ now.sub >= 0 ? subName(subs[now.sub], now.sub) : t('none') }}<Icon name="down" /></button></div>
    <div v-if="open" ref="menu" class="menu ep-menu" role="menu" :style="{ left: at.left + 'px', top: at.top + 'px', maxHeight: at.maxHeight + 'px' }" @keydown="arrows">
      <button v-for="(r, i) in rows" :key="i" type="button" class="menu-row" :class="{ on: r.on }" role="menuitemcheckbox" :aria-checked="r.on" :disabled="r.off" @click="pick(r)">
        <span>{{ r.label }}</span><Icon v-if="r.on" name="check" />
      </button>
    </div>
  </div>
</template>
