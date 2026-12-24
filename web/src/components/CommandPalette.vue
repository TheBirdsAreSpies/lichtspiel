<script setup lang="ts">
// The command palette (Ctrl+K or ⌘K): type to find a page, a setting to switch or a title, Enter runs it.
// Also the keyboard shortcuts of the frame: "/" the search, "g" then a letter a page, "?" the list of them.
// They do nothing while typing in a field, in the player or with a box open.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { get, list, picture, pref, savePref, session, type Item } from '../api';
import { t } from '../i18n';
import { applyLook } from '../look';
import { navList } from '../nav';
import { playing } from '../pip';
import { toast } from '../toast';
import Icon from './Icon.vue';
import Modal from './Modal.vue';

interface Cmd { key: string, label: string, hint?: string, icon: string, words?: string, keys?: string, run: () => void, item?: Item }

const router = useRouter();
const open = ref(false);
const keysOpen = ref(false);
const query = ref('');
const sel = ref(0);
const input = ref<HTMLInputElement | null>(null);
const listEl = ref<HTMLElement | null>(null);

const go = (to: string) => () => { router.push(to); };
function setPref(key: string, value: string, said: string) {
  savePref(key, value).catch(e => toast((e as Error).message));
  applyLook();
  toast(said);
}
const LOOKS: [string, string][] = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark'], ['oled', 'OLED (pure black)']];
const ACCENTS: [string, string][] = [['rose', 'Rose'], ['amber', 'Amber'], ['blue', 'Blue'], ['green', 'Green'], ['red', 'Red'], ['violet', 'Violet']];

// The shortcuts "g" + letter: [letter, address, label].
const GOTO: [string, string, string][] = [['h', '/', 'Home'], ['w', '/watchlist', 'Watchlist'], ['p', '/playlists', 'Playlists'], ['s', '/settings', 'Settings']];
const gotoKeys = (to: string) => { const g = GOTO.find(x => x[1] === to); return g ? 'g ' + g[0] : undefined; };

const commands = computed<Cmd[]>(() => {
  const me = session.me;
  const gray = pref('watchedGray', '0') === '1', dim = pref('watchedDim', '1') === '1';
  const page = (key: string, label: string, to: string, icon: string): Cmd => ({ key, label, hint: t('Go to'), icon, keys: gotoKeys(to), run: go(to) });
  const out: Cmd[] = [
    page('home', t('Home'), '/', 'home'),
    page('watchlist', t('Watchlist'), '/watchlist', 'mark'),
    ...navList.value.map(e => page('nav:' + e.key, e.title, e.to, e.icon)),
    page('calendar', t('Calendar'), '/calendar', 'chart'),
  ];
  if (me && me.can_download) out.push(page('downloads', t('Downloads'), '/downloads', 'download'));
  out.push(page('settings', t('Settings'), '/settings', 'settings'));
  if (me && me.admin) out.push(
    page('dashboard', t('Dashboard'), '/dashboard', 'dashboard'),
    page('server', t('Server settings'), '/server', 'dns'),
    page('libraries', t('Libraries'), '/libraries', 'folder'),
    page('users', t('Users & invites'), '/users', 'people'),
    page('reports', t('Reported problems'), '/reports', 'flag'),
    page('plugins', t('Plugins'), '/plugins', 'extension'),
  );
  if (me && me.channels) out.push(page('channels', t('TV channels'), '/channels', 'live'));
  if (me && me.movie_night) out.push(page('night', t('Movie night'), '/night', 'night'));
  if (me && me.can_clean_duplicates) out.push(page('duplicates', t('Duplicates'), '/duplicates', 'filter'));
  out.push(
    { key: 'gray', label: gray ? t('Watched posters in colour') : t('Watched posters in black and white'), hint: t('Setting'), icon: 'photo', words: 'grey gray black white colour color bw',
      run: () => setPref('watchedGray', gray ? '0' : '1', gray ? t('Watched posters are in colour') : t('Watched posters are in black and white')) },
    { key: 'dim', label: dim ? t('Do not darken watched posters') : t('Darken watched posters'), hint: t('Setting'), icon: 'photo', words: 'dim dark',
      run: () => setPref('watchedDim', dim ? '0' : '1', dim ? t('Watched posters are no longer darkened') : t('Watched posters are darkened')) },
    ...LOOKS.filter(([v]) => v !== pref('theme', 'system')).map(([v, l]): Cmd => ({ key: 'theme:' + v, label: t('Appearance: {name}', { name: t(l) }), hint: t('Setting'), icon: 'settings', words: 'theme',
      run: () => setPref('theme', v, t('Appearance: {name}', { name: t(l) })) })),
    ...ACCENTS.filter(([v]) => v !== pref('accent', 'rose')).map(([v, l]): Cmd => ({ key: 'accent:' + v, label: t('Accent color: {name}', { name: t(l) }), hint: t('Setting'), icon: 'settings', words: 'accent colour color',
      run: () => setPref('accent', v, t('Accent color: {name}', { name: t(l) })) })),
    { key: 'keys', label: t('Keyboard shortcuts'), hint: t('Help'), icon: 'menu', keys: '?', words: 'help keys', run: () => { keysOpen.value = true; } },
  );
  return out;
});

// Every word typed must be in the label or the extra words (any order, any case).
const norm = (s: string) => s.toLocaleLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
const shown = computed<Cmd[]>(() => {
  const words = norm(query.value).split(/\s+/).filter(Boolean);
  const cmds = words.length ? commands.value.filter(c => { const hay = norm(c.label + ' ' + (c.words || '')); return words.every(w => hay.includes(w)); }) : commands.value;
  const q = query.value.trim();
  if (!q) return cmds;
  const found: Cmd[] = (hits.value || []).map(it => ({ key: 'item:' + it.id, label: it.title, hint: sub(it), icon: 'movie', item: it, run: go('/item/' + it.id) }));
  return [...cmds, ...found, { key: 'search', label: t('Search for “{q}”', { q }), hint: t('Search'), icon: 'search', keys: '/', run: () => { router.push({ name: 'search', query: { q } }); } }];
});
const KINDS: Record<string, string> = { movie: 'Movie', show: 'Show', season: 'Season', episode: 'Episode', collection: 'Collection', artist: 'Artist', album: 'Album', track: 'Song' };
function sub(it: Item) {
  const bits = [KINDS[it.type] ? t(KINDS[it.type]) : '', it.type === 'episode' ? it.grandparentTitle || '' : it.type === 'season' ? it.parentTitle || '' : '', it.year ? String(it.year) : ''];
  return bits.filter(Boolean).join(' · ');
}

// Titles from the search, a moment after typing stops.
const hits = ref<Item[] | null>(null);
let timer = 0, seq = 0;
watch(query, q => {
  sel.value = 0;
  clearTimeout(timer); hits.value = null;
  const s = q.trim(); if (s.length < 2) return;
  const mine = ++seq;
  timer = window.setTimeout(async () => {
    try {
      const r = list<Item>(await get('/hubs/search?query=' + encodeURIComponent(s)));
      if (mine === seq) hits.value = r.slice(0, 8);
    } catch { /* the palette goes on without titles */ }
  }, 250);
});
watch(shown, s => { if (sel.value >= s.length) sel.value = Math.max(0, s.length - 1); });

function show() {
  query.value = ''; sel.value = 0; hits.value = null; open.value = true;
  nextTick(() => input.value?.focus());
}
function close() { open.value = false; }
function run(c: Cmd | undefined) {
  if (!c) return;
  close();
  c.run();
}
function move(d: number) {
  const n = shown.value.length; if (!n) return;
  sel.value = (sel.value + d + n) % n;
  nextTick(() => listEl.value?.querySelector('.on')?.scrollIntoView({ block: 'nearest' }));
}
function onInputKey(e: KeyboardEvent) {
  if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
  else if (e.key === 'Enter') { e.preventDefault(); run(shown.value[sel.value]); }
  else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); }
}

// The keys of the whole frame.
const typing = (el: EventTarget | null) => {
  const e = el as HTMLElement | null;
  return !!e && (e.isContentEditable || e.tagName === 'TEXTAREA' || e.tagName === 'SELECT' || (e.tagName === 'INPUT' && !['checkbox', 'radio', 'range', 'button'].includes((e as HTMLInputElement).type)));
};
let gAt = 0;
function onKey(e: KeyboardEvent) {
  if (!session.me) return;
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
    if (playing.id && !playing.small) return;
    e.preventDefault();
    if (open.value) close(); else { keysOpen.value = false; show(); }
    return;
  }
  if (open.value || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || typing(e.target)) return;
  if ((playing.id && !playing.small) || document.querySelector('.modal-back, .menu')) return;
  if (gAt && Date.now() - gAt < 1500) {
    gAt = 0;
    const g = GOTO.find(x => x[0] === e.key.toLowerCase());
    if (g) { e.preventDefault(); router.push(g[1]); }
    return;
  }
  gAt = 0;
  if (e.key === 'g') gAt = Date.now();
  else if (e.key === '/') {
    const box = document.querySelector<HTMLInputElement>('.top .search input');
    if (box && box.offsetParent) { e.preventDefault(); box.focus(); box.select(); }
    else { e.preventDefault(); show(); }
  } else if (e.key === '?') { e.preventDefault(); keysOpen.value = true; }
}
onMounted(() => document.addEventListener('keydown', onKey));
onBeforeUnmount(() => document.removeEventListener('keydown', onKey));

const SHORTCUTS = computed<[string, string][]>(() => [
  [(/Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : t('Ctrl') + '+') + 'K', t('Open the command palette')],
  ['/', t('Search')],
  ...GOTO.map(([k, , l]): [string, string] => ['g ' + k, t('Go to {page}', { page: t(l) })]),
  ['← → ↑ ↓', t('From poster to poster (with a poster focused)')],
  ['?', t('This list')],
]);
defineExpose({ show });
</script>

<template>
  <Teleport v-if="open" to="body">
    <div class="modal-back cmdk-back" @mousedown.self="close">
      <div class="cmdk" role="dialog" aria-modal="true" :aria-label="t('Command palette')">
        <div class="cmdk-in">
          <Icon name="search" />
          <input ref="input" v-model="query" type="text" :placeholder="t('Type a command, a page or a title …')" :aria-label="t('Command palette')"
            role="combobox" aria-expanded="true" aria-controls="cmdk-list" :aria-activedescendant="shown[sel] ? 'cmdk-' + sel : undefined" autocomplete="off" spellcheck="false" @keydown="onInputKey">
          <kbd>Esc</kbd>
        </div>
        <ul id="cmdk-list" ref="listEl" class="cmdk-list" role="listbox">
          <li v-for="(c, i) in shown" :id="'cmdk-' + i" :key="c.key" role="option" :aria-selected="i === sel" :class="{ on: i === sel }" @mousemove="sel = i" @click="run(c)">
            <img v-if="c.item && c.item.thumb" class="cmdk-pic" :src="picture(c.item.thumb, 80)" alt="" loading="lazy">
            <span v-else class="cmdk-ic"><Icon :name="c.icon" /></span>
            <span class="cmdk-t">{{ c.label }}</span>
            <span v-if="c.hint" class="cmdk-h">{{ c.hint }}</span>
            <kbd v-if="c.keys">{{ c.keys }}</kbd>
          </li>
          <li v-if="!shown.length" class="cmdk-none">{{ t('Nothing found.') }}</li>
        </ul>
      </div>
    </div>
  </Teleport>
  <Modal v-if="keysOpen" :title="t('Keyboard shortcuts')" @close="keysOpen = false">
    <table class="cmdk-keys">
      <tbody><tr v-for="[k, l] in SHORTCUTS" :key="k"><td><kbd>{{ k }}</kbd></td><td>{{ l }}</td></tr></tbody>
    </table>
    <p class="dim small">{{ t('In the player, “?” shows its own keys.') }}</p>
    <template #actions><button @click="keysOpen = false">{{ t('Close') }}</button></template>
  </Modal>
</template>
