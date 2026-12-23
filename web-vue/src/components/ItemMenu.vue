<script setup lang="ts">
// The "⋯" of a title's page, as in the classic app: share, the owner's tools (details downloaded again,
// analyzing, the match, optimizing, the theme music, taking merged versions apart, who may see it), the play
// history, the media info and deleting the file. Each tool with its box.
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import { useRouter } from 'vue-router';
import { api, get, list, session, type Item } from '../api';
import { poke } from '../activity';
import { fmtDateTime, fmtDur, fmtNum, fmtSize, isPlayable, isWatched, langName, seasonTitle } from '../format';
import AddToDialog from './AddToDialog.vue';
import TogetherDialog from './TogetherDialog.vue';
import PlayOnDialog from './PlayOnDialog.vue';
import DownloadDialog from './DownloadDialog.vue';
import GuestLinkDialog from './GuestLinkDialog.vue';
import EditDetails from './EditDetails.vue';
import ReportDialog from './ReportDialog.vue';
import { addToQueue } from '../queue';
import { t } from '../i18n';
import { toast } from '../toast';
import Icon from './Icon.vue';
import Modal from './Modal.vue';
import AccessDialog from './AccessDialog.vue';
import { codecsQuery } from '../codecs';
import Skeleton from './Skeleton.vue';

// card: the menu of a poster (its small "⋯", the menu put on the page so the card does not cut it off),
// with what the title's page has as buttons first: select, watchlist, add to …, watched or not.
// bare: no button of its own, opened at another one with openAt (a season's tab); has "Edit details" as well.
// cont: on the Continue Watching row (it can be taken off there).
const props = defineProps<{ item: Item, card?: boolean, bare?: boolean, selectable?: boolean, cont?: boolean }>();
const emit = defineEmits<{ changed: [], select: [], removed: [] }>();
const router = useRouter();
// (The page's item has more than the Item type says: the match, the optimized copy, every stream.)
type Any = Record<string, any>; // eslint-disable-line @typescript-eslint/no-explicit-any
const it = computed(() => props.item as Item & Any);
const x = computed<Any>(() => it.value.extra || {});
const admin = computed(() => !!(session.me && session.me.admin));
const matchable = computed(() => it.value.type === 'movie' || it.value.type === 'show');
const deletable = computed(() => !!(session.me && session.me.can_delete) && it.value.type !== 'clip' && !x.value.extra_type);
const name = computed(() => {
  const i = it.value;
  return i.type === 'episode' && i.grandparentTitle ? `${i.grandparentTitle} · ${i.title}` : i.type === 'season' ? `${i.parentTitle || ''} · ${seasonTitle(i.title)}` : i.title;
});

// ---- the menu itself
const open = ref(false);
const btn = ref<HTMLElement | null>(null);
const menu = ref<HTMLElement | null>(null);
const outside = (e: Event) => { const own = props.bare ? menu.value : btn.value && btn.value.parentElement; if (own && !own.contains(e.target as Node)) close(); };
const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') { close(); anchor?.focus(); } };
function close() { open.value = false; document.removeEventListener('click', outside); document.removeEventListener('keydown', escape); }
const at = ref({ left: 0, top: 0 });
// The page's button: the menu opens upwards when there is no room below it but above.
const up = ref(false);
const room = ref(0);
async function toggle() {
  open.value = !open.value;
  if (open.value) setTimeout(() => document.addEventListener('click', outside), 0); else { document.removeEventListener('click', outside); return; }
  up.value = false;
  if (props.card) at.value = { left: -9999, top: 0 }; // measured first, out of sight
  await nextTick();
  const m = menu.value, el = btn.value; if (!m || !el) return;
  // Below the button where its real height fits, else above it where that fits, else as low as the window allows.
  const b = el.getBoundingClientRect(), w = m.offsetWidth, h = m.offsetHeight;
  const below = b.bottom + 4 + h <= innerHeight - 8, above = b.top - h - 4 >= 8;
  if (props.card) at.value = { left: Math.max(8, Math.min(innerWidth - w - 8, b.right - w)), top: below ? b.bottom + 4 : above ? b.top - h - 4 : Math.max(8, innerHeight - h - 8) };
  else {
    // Where neither fits, the side with more room, the menu as tall as that room (and scrolling).
    up.value = !below && (above || b.top > innerHeight - b.bottom);
    room.value = below || above ? 0 : Math.floor((up.value ? b.top - 4 - 8 : innerHeight - b.bottom - 4 - 8));
  }
}
// Below the button it was opened at, its right edge at the button's; above it when only there is room. The
// same button again closes it (toggle).
let anchor: HTMLElement | null = null;
async function openAt(el: HTMLElement, toggle = false) {
  const again = open.value && anchor === el;
  close();
  if (again && toggle) return;
  anchor = el; open.value = true;
  document.addEventListener('keydown', escape);
  setTimeout(() => { if (open.value) document.addEventListener('click', outside); }, 0);
  await nextTick();
  const m = menu.value; if (!m) return;
  const b = el.getBoundingClientRect(), w = m.offsetWidth, h = m.offsetHeight;
  const below = b.bottom + 4 + h <= innerHeight - 8, above = b.top - h - 4 >= 8;
  at.value = { left: Math.max(8, Math.min(b.right - w, innerWidth - w - 8)), top: below ? b.bottom + 4 : above ? b.top - h - 4 : Math.max(8, innerHeight - h - 8) };
  await nextTick();
  m.querySelector<HTMLElement>('.menu-row')?.focus({ preventScroll: true });
}
defineExpose({ openAt });
onBeforeUnmount(close);
type Box = '' | 'edit' | 'addto' | 'together' | 'playon' | 'download' | 'report' | 'share' | 'guest' | 'match' | 'optimize' | 'access' | 'history' | 'info' | 'delete' | 'unmatch';
const box = ref<Box>('');
function pick(b: Box | (() => void)) {
  close();
  if (typeof b === 'function') b(); else { box.value = b; if (b === 'match') search(); if (b === 'history') loadHistory(); if (b === 'info') { loadDecision(); loadInfo(); } }
}
// How this browser would play it (Media info): the file as it is, repackaged, or converted, and why.
const decision = ref('');
async function loadDecision() {
  decision.value = '…';
  try {
    const d = await get<{ method: string, reasons?: string[] }>(`/library/metadata/${it.value.id}/decision${codecsQuery()}`);
    const words: Record<string, string> = { direct: t('Plays the original file directly'), remux: t('Repackaged on the fly (picture untouched)'), transcode: t('Converted on the fly') };
    decision.value = (words[d.method] || d.method) + ((d.reasons || []).length ? ' — ' + (d.reasons || []).map(x => t(x)).join('; ') : '');
  } catch { decision.value = ''; }
}
const fail = (e: unknown) => toast((e as Error).message, 6000);

// ---- a poster's own entries
async function watchlist() {
  try { await api('PUT', `/api/items/${it.value.id}/watchlist`, { watchlist: !it.value.watchlist }); toast(it.value.watchlist ? t('Removed from your watchlist') : t('Added to your watchlist')); emit('changed'); } catch (e) { fail(e); }
}
async function markWatched(watched: boolean) {
  try { await api('POST', `/:/${watched ? 'scrobble' : 'unscrobble'}?key=${it.value.id}`); toast(watched ? t('Marked as watched') : t('Marked as unwatched')); emit('changed'); } catch (e) { fail(e); }
}
async function uncontinue() {
  try { await api('POST', '/api/continue/remove', { ids: [it.value.id] }); toast(t('Removed from Continue Watching')); emit('removed'); } catch (e) { fail(e); }
}
const started = computed(() => !isWatched(it.value) && ((it.value.viewOffset || 0) > 0 || (it.value.viewedLeafCount || 0) > 0));

// ---- the owner's tools without a box
async function refresh() {
  toast(t('Downloading details…'));
  try { const r = await api<{ message: string }>('POST', `/library/metadata/${it.value.id}/refresh`); toast(t(r.message), 4000); emit('changed'); } catch (e) { fail(e); }
}
async function analyze(deep: boolean) {
  try { await api('POST', `/library/metadata/${it.value.id}/${deep ? 'deepanalyze' : 'analyze'}`); toast(t('Analyzing — progress is shown at the top')); poke(); } catch (e) { fail(e); }
}
async function unmatch() {
  box.value = '';
  try { const r = await api<{ message: string }>('DELETE', `/library/metadata/${it.value.id}/match`); toast(t(r.message), 4000); emit('changed'); } catch (e) { fail(e); }
}
async function cutTheme() {
  toast(t('Cutting the theme music…'));
  try {
    const r = await api<{ folder_theme?: string }>('POST', `/library/metadata/${it.value.id}/theme`);
    toast(r.folder_theme ? t('Theme music cut. The theme file in the show’s folder is played instead: {path}', { path: r.folder_theme }) : t('Theme music cut'), r.folder_theme ? 8000 : 3000);
  } catch (e) { toast(t((e as Error).message), 6000); }
}
async function split() {
  try { const r = await api<{ split: number }>('POST', `/library/metadata/${it.value.id}/split`); toast(t('{n} versions are separate titles again', { n: r.split })); emit('changed'); } catch (e) { fail(e); }
}

// ---- share: a link to this page, for someone with an account here
const link = computed(() => `${location.origin}${location.pathname}#/item/${it.value.id}`);
async function share() {
  close();
  if (navigator.share && matchMedia('(pointer: coarse)').matches) {
    try { await navigator.share({ title: name.value, url: link.value }); return; } catch (e) { if ((e as Error).name === 'AbortError') return; }
  }
  pick('share');
}
const linkInput = ref<HTMLInputElement | null>(null);
async function copyLink() {
  const inp = linkInput.value; if (!inp) return;
  inp.select();
  let done = false;
  try { if (navigator.clipboard && isSecureContext) { await navigator.clipboard.writeText(inp.value); done = true; } } catch { /* not allowed */ }
  if (!done) { try { done = document.execCommand('copy'); } catch { /* old browser */ } }
  toast(done ? t('Link copied') : t('Press Ctrl+C to copy the link'));
}

// ---- match: the right online entry when the automatic one was wrong or missing
interface Match { source: string, id: string, title: string, year?: number, thumb?: string, summary?: string, score: number }
const mTitle = ref(''), mYear = ref(''), matches = ref<Match[] | null>(null), mError = ref('');
async function search() {
  if (!mTitle.value && !matches.value) { mTitle.value = x.value.file_title || it.value.title; mYear.value = it.value.year ? String(it.value.year) : ''; }
  matches.value = null; mError.value = '';
  try { matches.value = (await get<{ matches: Match[] }>(`/library/metadata/${it.value.id}/matches?title=${encodeURIComponent(mTitle.value)}&year=${encodeURIComponent(mYear.value)}`)).matches; }
  catch (e) { mError.value = (e as Error).message; }
}
async function choose(c: Match) {
  // The box closes at once; the details come in the background and the page is drawn again when they are there.
  box.value = '';
  toast(t('Downloading details for {title}…', { title: c.title }), 60000);
  try { const a = await api<{ message: string }>('PUT', `/library/metadata/${it.value.id}/match`, { source: c.source, id: c.id }); toast(t(a.message), 4000); emit('changed'); } catch (e) { fail(e); }
}

// ---- optimize: a copy every browser plays as it is
const KINDS: [string, string][] = [['tv', 'Optimized for TV (1080p, 8 Mbps)'], ['mobile', 'Optimized for mobile (720p, 2 Mbps)'], ['original', 'Original quality (same size, up to 20 Mbps)']];
const quality = ref('tv');
const optimized = computed<Any | null>(() => x.value.optimized || null);
async function optimize() {
  try { const r = await api<{ videos: number }>('POST', `/library/metadata/${it.value.id}/optimize`, { quality: quality.value }); toast(t('Optimizing {n} video(s) — progress is shown at the top', { n: r.videos }), 5000); box.value = ''; poke(); } catch (e) { fail(e); }
}
const sureOptDelete = ref(false);
async function deleteOptimized() {
  try { const r = await api<{ removed: number }>('DELETE', `/library/metadata/${it.value.id}/optimize`); toast(t('{n} optimized version(s) deleted', { n: r.removed })); box.value = ''; sureOptDelete.value = false; emit('changed'); } catch (e) { fail(e); }
}

// ---- play history
interface Seen { at: number, user?: string, manual?: boolean, item: Item }
const history = ref<Seen[] | null>(null);
async function loadHistory() {
  history.value = null;
  try { history.value = (await get<{ history: Seen[] }>(`/library/metadata/${it.value.id}/history`)).history; } catch (e) { fail(e); box.value = ''; }
}
const epName = (e: Item) => `${t('S{n}', { n: e.parentIndex || 0 })}${t('E{n}', { n: e.index || 0 })} · ${e.title}`;

// ---- media info: every stream of the file
const media = computed<Any | null>(() => ((it.value.Media || [])[0] as Any) || null);
// All there is to know about each file (the parts of a split one, other versions), read by the server now; until it
// is there, or when that fails, what the library knows about the first file.
const infoFiles = ref<Any[]>([]);
async function loadInfo() {
  const id = it.value.id;
  infoFiles.value = [];
  if (!media.value) return;
  try { const r = await get<{ files?: Any[] }>(`/library/metadata/${id}/mediainfo`); if (it.value.id === id) infoFiles.value = r.files || []; } catch { /* what the library knows stays */ }
}
const infoShown = computed<Any[]>(() => {
  const first: Any = { ...media.value, part: 0 };
  if (!infoFiles.value.length) return [first];
  return infoFiles.value.map((f, i) => (f.streams ? f : { ...f, streams: i ? [] : first.streams, unread: true }));
});
const versionNo = (f: Any) => [...new Set(infoShown.value.map(x => x.id))].indexOf(f.id) + 1;
const infoFileRows = (f: Any) => shown([[t('File'), f.file || f.name], [t('Size'), f.size ? fmtSize(f.size) : ''], [t('Length'), fmtDur(f.duration)],
  [t('Bitrate'), rate(f.bitrate)]]);
const rate = (k?: number) => (!k ? '' : k >= 10_000 ? fmtNum(k / 1000, 1) + ' Mbit/s' : fmtNum(k, 0) + ' kbit/s');
const STREAM: Record<string, string> = { video: 'Video', audio: 'Audio', subtitle: 'Subtitles' };
const hdr = (s: Any) => (s.dovi ? 'Dolby Vision' : s.hdr10plus ? 'HDR10+' : s.color_transfer === 'smpte2084' ? 'HDR10' : s.color_transfer === 'arib-std-b67' ? 'HLG' : '');
const shown = (rows: (null | [string, unknown])[]) => rows.filter((r): r is [string, unknown] => !!r && r[1] !== undefined && r[1] !== null && r[1] !== '' && r[1] !== 0);
// What deep analysis found: from the slowest connection level to the fastest.
function neededSpeed(m: Any) {
  const k = String(m.requiredBandwidths || '').split(',').map(Number).filter(n => n > 0 && n < 2147483647);
  if (!k.length) return t('Not measured yet — use Deep analysis');
  const mbit = (n: number) => fmtNum(n / 1000, 1);
  const a = Math.max(...k), b = Math.min(...k);
  return a === b ? mbit(a) + ' Mbit/s' : `${mbit(b)}–${mbit(a)} Mbit/s`;
}
const fileRows = computed(() => {
  const m = media.value; if (!m) return [];
  const opt = optimized.value;
  return shown([[t('File'), m.file], [t('File type'), String(m.container || '').toUpperCase()], [t('Size'), m.size ? fmtSize(m.size) : ''],
    [t('Length'), fmtDur(it.value.duration)], [t('Bitrate'), m.bitrate ? fmtNum(m.bitrate / 1000, 1) + ' Mbit/s' : ''],
    [t('Connection speed needed'), neededSpeed(m)],
    (m.Part || []).length > 1 ? [t('Parts'), t('{n} files, played one after the other', { n: m.Part.length })] : null,
    opt ? [t('Optimized version'), `${opt.quality}, ${fmtSize(opt.size || 0)}`] : null,
    [t('Subtitle files'), (m.subtitles || []).filter((s: Any) => !s.embedded).map((s: Any) => s.file).join(', ')]]);
});
const language = (s: Any) => (!s.language || s.language === 'und' ? '' : langName(s.language) === s.language ? s.language : `${langName(s.language)} (${s.language})`);
const streamRows = (s: Any) => shown([[t('Codec'), String(s.codec || '').toUpperCase() + (s.profile ? ` (${s.profile})` : '')], [t('Level'), s.level], [t('Language'), language(s)], [t('Title'), s.title],
  [t('Kind'), [s.forced ? t('forced') : '', s.sdh ? 'SDH' : ''].filter(Boolean).join(', ')],
  s.width ? [t('Resolution'), `${s.width}×${s.height}`] : null, s.coded && s.coded !== `${s.width}×${s.height}` ? [t('Coded size'), s.coded] : null,
  [t('Aspect ratio'), s.aspect ? fmtNum(s.aspect, 2) + ':1' : ''], [t('Pixel aspect ratio'), s.pixel_aspect],
  [t('Frame rate'), s.frame_rate ? t('{n} fps', { n: fmtNum(s.frame_rate) }) + (s.interlaced ? ` (${t('interlaced')})` : '') : ''],
  [t('Bitrate'), rate(s.bitrate)], [t('Bit depth'), s.bit_depth ? t('{n}-bit', { n: s.bit_depth }) : ''],
  [t('HDR'), hdr(s) + (s.dovi_profile ? ` (${t('Profile {n}', { n: s.dovi_profile })})` : '')],
  [t('Chroma subsampling'), s.chroma], [t('Chroma location'), s.chroma_location], [t('Color space'), s.color_space], [t('Color primaries'), s.color_primaries],
  [t('Color transfer'), s.kind === 'video' ? s.color_transfer : ''], [t('Color range'), s.color_range], [t('Reference frames'), s.refs],
  [t('Channels'), s.channels ? `${s.channels}${s.channel_layout ? ' (' + s.channel_layout + ')' : ''}` : ''], [t('Sampling rate'), s.sample_rate ? fmtNum(s.sample_rate / 1000) + ' kHz' : '']]);

// ---- delete the file(s) from disk, confirmed by typing the name
const typed = ref('');
const word = computed(() => (it.value.type === 'episode' ? it.value.title : name.value));
const deleteText = computed(() => (isPlayable(it.value)
  ? t('Delete “{title}” from disk? The file is deleted for good; this cannot be undone.', { title: name.value })
    + (it.value.sharedFile ? ' ' + t('The file holds episodes {a}–{b}; all of them go with it.', { a: it.value.sharedFile.first, b: it.value.sharedFile.last }) : '')
  : t('Delete all {n} episodes of “{title}” from disk? The files are deleted for good; this cannot be undone.', { n: it.value.leafCount || 0, title: name.value })));
async function remove() {
  if (typed.value.trim() !== word.value) return;
  try {
    const r = await api<{ deleted: number }>('DELETE', '/library/metadata/' + it.value.id);
    toast(t('{n} file(s) deleted', { n: r.deleted }), 4000);
    box.value = '';
    if (props.bare) { emit('removed'); return; } // the page it was opened on is another one's
    // Its page no longer exists: back to its show or season if that is still there, else to the library.
    const up = it.value.parentRatingKey || it.value.grandparentRatingKey;
    const still = up ? list<Item>(await get('/library/metadata/' + up).catch(() => null))[0] : null;
    router.replace(still ? '/item/' + still.id : '/library/' + it.value.librarySectionID);
  } catch (e) { fail(e); }
}
</script>

<template>
  <span class="menu-wrap" :class="{ 'card-menu': card || bare }">
    <button v-if="card && !bare" ref="btn" type="button" class="more" :class="{ open }" :title="t('More')" :aria-label="t('More')" aria-haspopup="menu" :aria-expanded="open" @click.prevent.stop="toggle"><Icon name="more" /></button>
    <button v-else-if="!bare" ref="btn" class="iconbtn round" :title="t('More')" :aria-label="t('More')" aria-haspopup="menu" :aria-expanded="open" @click="toggle"><Icon name="more" /></button>
    <Teleport to="body" :disabled="!card && !bare">
    <div v-if="open" ref="menu" class="menu item-menu" :class="{ 'side-menu': card || bare, up: up && !card && !bare }" role="menu" :style="card || bare ? { left: at.left + 'px', top: at.top + 'px' } : room ? { maxHeight: room + 'px' } : undefined">
      <!-- In the order of the classic app's menu, on a poster and on a title's page alike. -->
      <template v-if="card && selectable">
        <button class="menu-row" role="menuitem" @click="pick(() => emit('select'))">{{ t('Select') }}</button>
        <hr>
      </template>
      <!-- A season's tab on its show's page: the season's own page. -->
      <template v-if="bare && it.type === 'season'">
        <button class="menu-row" role="menuitem" @click="pick(() => router.push('/item/' + it.id))">{{ t('Open season') }}</button>
        <hr>
      </template>
      <button v-if="isPlayable(it) || it.type === 'show' || it.type === 'season'" class="menu-row" role="menuitem" @click="pick('together')">{{ t('Watch together') }}</button>
      <button v-if="(isPlayable(it) || it.type === 'show' || it.type === 'season') && it.type !== 'clip' && !it.missing" class="menu-row" role="menuitem" @click="pick('playon')">{{ t('Play on …') }}</button>
      <button class="menu-row" role="menuitem" @click="share">{{ t('Share') }}</button>
      <button v-if="session.me?.guest_links && (it.type === 'movie' || it.type === 'episode') && !it.missing" class="menu-row" role="menuitem" @click="pick('guest')">{{ t('Guest link…') }}</button>
      <button v-if="it.type !== 'clip' && !it.missing" class="menu-row" role="menuitem" @click="pick(() => addToQueue(it))">{{ t('Add to queue') }}</button>
      <button v-if="cont" class="menu-row" role="menuitem" @click="pick(uncontinue)">{{ t('Remove from Continue Watching') }}</button>
      <button v-if="it.type !== 'clip'" class="menu-row" role="menuitem" @click="pick(watchlist)">{{ it.watchlist ? t('Remove from watchlist') : t('Add to watchlist') }}</button>
      <button class="menu-row" role="menuitem" @click="pick('addto')">{{ t('Add to …') }}</button>
      <button class="menu-row" role="menuitem" @click="pick(() => markWatched(!isWatched(it)))">{{ isWatched(it) ? t('Mark as unwatched') : t('Mark as watched') }}</button>
      <button v-if="started" class="menu-row" role="menuitem" @click="pick(() => markWatched(false))">{{ t('Mark as unwatched') }}</button>
      <template v-if="admin">
        <hr>
        <button class="menu-row" role="menuitem" @click="pick(refresh)">{{ t('Refresh metadata') }}</button>
        <button class="menu-row" role="menuitem" @click="pick(() => analyze(false))">{{ t('Analyze') }}</button>
        <button class="menu-row" role="menuitem" @click="pick(() => analyze(true))">{{ t('Deep analysis') }}</button>
        <button v-if="bare" class="menu-row" role="menuitem" @click="pick('edit')">{{ t('Edit details') }}</button>
        <button v-if="matchable" class="menu-row" role="menuitem" @click="pick('match')">{{ x.metadata_source ? t('Fix match…') : t('Match…') }}</button>
        <button v-if="matchable && x.metadata_source" class="menu-row" role="menuitem" @click="pick('unmatch')">{{ t('Unmatch') }}</button>
        <button class="menu-row" role="menuitem" @click="pick('optimize')">{{ t('Optimize…') }}</button>
        <button v-if="it.type === 'show'" class="menu-row" role="menuitem" @click="pick(cutTheme)">{{ t('Cut theme music') }}</button>
        <button v-if="(it.Media || []).length > 1" class="menu-row" role="menuitem" @click="pick(split)">{{ t('Split the merged versions') }}</button>
      </template>
      <button v-if="session.me?.can_download && it.type !== 'clip'" class="menu-row" role="menuitem" @click="pick('download')">{{ t('Download…') }}</button>
      <button v-if="admin && it.librarySectionID" class="menu-row" role="menuitem" @click="pick('access')">{{ t('Grant access…') }}</button>
      <hr>
      <button class="menu-row" role="menuitem" @click="pick('history')">{{ t('View play history') }}</button>
      <button v-if="it.type !== 'clip'" class="menu-row" role="menuitem" @click="pick('report')">{{ t('Report a problem') }}</button>
      <button v-if="isPlayable(it)" class="menu-row" role="menuitem" @click="pick('info')">{{ t('Media info') }}</button>
      <template v-if="deletable">
        <hr>
        <button class="menu-row danger-text" role="menuitem" @click="typed = ''; pick('delete')">{{ t('Delete…') }}</button>
      </template>
    </div>
    </Teleport>
    <TogetherDialog v-if="box === 'together'" :item="it" @close="box = ''" />
    <PlayOnDialog v-if="box === 'playon'" :item="it" @close="box = ''" />
    <AddToDialog v-if="box === 'addto'" :item="it" @close="box = ''" @changed="emit('changed')" />
    <DownloadDialog v-if="box === 'download'" :item="it" @close="box = ''" />
    <EditDetails v-if="box === 'edit'" :id="it.id" @close="box = ''" @saved="emit('changed')" />
    <ReportDialog v-if="box === 'report'" :item="it" @close="box = ''" />

    <GuestLinkDialog v-if="box === 'guest'" :item="it" :name="name" @close="box = ''" />

    <Modal v-if="box === 'share'" :title="t('Share “{title}”', { title: name })" @close="box = ''">
      <p class="dim">{{ t('Anyone with an account on this server who may see this library can open it.') }}</p>
      <input ref="linkInput" :value="link" class="full" readonly @focus="($event.target as HTMLInputElement).select()">
      <template #actions>
        <button class="primary" @click="copyLink">{{ t('Copy link') }}</button>
        <button @click="box = ''">{{ t('Close') }}</button>
      </template>
    </Modal>

    <Modal v-if="box === 'unmatch'" :title="t('Unmatch')" @close="box = ''">
      <p>{{ t('Remove the online details of "{title}"? It goes back to the file name and is not matched automatically again until you pick a match.', { title: it.title }) }}</p>
      <template #actions>
        <button class="danger" @click="unmatch">{{ t('Unmatch') }}</button>
        <button @click="box = ''">{{ t('Cancel') }}</button>
      </template>
    </Modal>

    <Modal v-if="box === 'match'" :title="x.metadata_source ? t('Fix match') : t('Match')" wide @close="box = ''">
      <form class="form" @submit.prevent="search">
        <label>{{ t('Title') }}</label><div class="val"><input v-model="mTitle" class="full"></div>
        <label>{{ t('Year') }}</label><div class="val"><input v-model="mYear" class="short"></div>
        <span></span><div class="val"><button class="primary" type="submit">{{ t('Search') }}</button></div>
      </form>
      <p v-if="mError" class="err">{{ mError }}</p>
      <p v-else-if="matches === null" class="dim">{{ t('Searching…') }}</p>
      <p v-else-if="!matches.length" class="dim">{{ t('Nothing found. Try another spelling or leave the year empty.') }}</p>
      <div v-else class="pick-list">
        <button v-for="c in matches" :key="c.source + c.id" class="pick match-pick" @click="choose(c)">
          <img v-if="c.thumb" :src="c.thumb" alt="" referrerpolicy="no-referrer"><span v-else class="initials">{{ c.title[0] || '?' }}</span>
          <span class="grow">
            <b>{{ c.title }}</b><template v-if="c.year"> ({{ c.year }})</template>
            <span class="dim block">{{ c.source }} · {{ t('fit {n}%', { n: Math.round(Math.max(0, Math.min(1, c.score)) * 100) }) }}</span>
            <span v-if="c.summary" class="ep-plot">{{ c.summary }}</span>
          </span>
        </button>
      </div>
      <template #actions><button @click="box = ''">{{ t('Close') }}</button></template>
    </Modal>

    <Modal v-if="box === 'optimize'" :title="t('Optimize “{title}”', { title: it.title })" @close="box = ''; sureOptDelete = false">
      <p class="dim">{{ t('Saves a copy as MP4 (H.264 video, stereo AAC sound) that browsers, phones and TVs play directly. It is played instead of the original whenever the original would have to be converted, which saves the server work while watching. Copies are kept in the server’s data folder (optimized).') }}</p>
      <p v-if="!isPlayable(it)" class="dim">{{ t('Every episode is optimized, one after the other.') }}</p>
      <p v-if="optimized">{{ t('Already optimized: {kind}, {size}.', { kind: t((KINDS.find(k => k[0] === optimized!.quality) || ['', optimized.quality])[1]), size: fmtSize(optimized.size || 0) }) }}</p>
      <div class="form">
        <label>{{ t('Quality') }}</label>
        <div class="val"><select v-model="quality"><option v-for="[v, l] in KINDS" :key="v" :value="v">{{ t(l) }}</option></select></div>
      </div>
      <p v-if="sureOptDelete" class="err">{{ t('Delete the optimized versions of this video?') }}</p>
      <template #actions>
        <template v-if="sureOptDelete">
          <button class="danger" @click="deleteOptimized">{{ t('Delete') }}</button>
          <button @click="sureOptDelete = false">{{ t('Cancel') }}</button>
        </template>
        <template v-else>
          <button class="primary" @click="optimize">{{ t('Optimize') }}</button>
          <button v-if="optimized || !isPlayable(it)" class="danger" @click="sureOptDelete = true">{{ t('Delete optimized versions') }}</button>
          <button @click="box = ''">{{ t('Cancel') }}</button>
        </template>
      </template>
    </Modal>

    <AccessDialog v-if="box === 'access' && it.librarySectionID" :section="Number(it.librarySectionID)" for-item @close="box = ''" />

    <Modal v-if="box === 'history'" :title="t('Play history: {title}', { title: it.title })" @close="box = ''">
      <Skeleton v-if="history === null" :n="3" />
      <div v-else-if="history.length" class="table-wrap">
        <table class="table">
          <tbody><tr><th>{{ t('When') }}</th><th v-if="admin">{{ t('Who') }}</th><th v-if="!isPlayable(it)">{{ t('Episode') }}</th><th></th></tr>
          <tr v-for="(e, i) in history" :key="i">
            <td class="nowrap">{{ fmtDateTime(e.at) }}</td>
            <td v-if="admin">{{ e.user || '–' }}</td>
            <td v-if="!isPlayable(it)"><RouterLink :to="'/item/' + e.item.id" @click="box = ''">{{ epName(e.item) }}</RouterLink></td>
            <td class="dim">{{ e.manual ? t('marked as watched') : t('watched') }}</td>
          </tr></tbody>
        </table>
      </div>
      <p v-else class="dim">{{ t('Not watched yet.') }}</p>
      <template #actions><button @click="box = ''">{{ t('Close') }}</button></template>
    </Modal>

    <Modal v-if="box === 'info'" :title="t('Media info')" wide @close="box = ''">
      <p v-if="!media" class="dim">{{ t('This entry has no video file') }}</p>
      <template v-else>
        <div class="kv"><template v-for="[k, v] in fileRows" :key="k"><div class="dim">{{ k }}</div><div class="break">{{ v }}</div></template>
          <template v-if="decision"><div class="dim">{{ t('In your browser') }}</div><div>{{ decision }}</div></template></div>
        <p v-if="media.probed === false" class="dim">{{ t('The file has not been read with ffprobe yet — use Analyze.') }}</p>
        <template v-for="(f, i) in infoShown" :key="i">
          <template v-if="infoShown.length > 1">
            <h2 class="info-file">{{ f.part || infoShown[i + 1]?.part ? t('Part {n}', { n: f.part + 1 }) : t('Version {n}', { n: versionNo(f) }) }}</h2>
            <div class="kv"><template v-for="[k, v] in infoFileRows(f)" :key="k"><div class="dim">{{ k }}</div><div class="break">{{ v }}</div></template></div>
            <p v-if="f.unread" class="dim">{{ t('This file could not be read.') }}</p>
          </template>
          <div class="info-streams">
            <section v-for="s in (f.streams || [])" :key="s.kind + s.index">
              <h3>{{ t(STREAM[s.kind] || s.kind) }} #{{ s.index }}<template v-if="s.default"> · {{ t('default') }}</template></h3>
              <div class="kv"><template v-for="[k, v] in streamRows(s)" :key="k"><div class="dim">{{ k }}</div><div class="break">{{ v }}</div></template></div>
            </section>
          </div>
        </template>
      </template>
      <template #actions><button @click="box = ''">{{ t('Close') }}</button></template>
    </Modal>

    <Modal v-if="box === 'delete'" :title="deleteText" @close="box = ''">
      <p class="dim">{{ t('Type “{name}” to confirm.', { name: word }) }}</p>
      <form @submit.prevent="remove"><input v-model="typed" class="full" :placeholder="word" autocomplete="off"></form>
      <template #actions>
        <button class="danger" :disabled="typed.trim() !== word" @click="remove">{{ t('Delete') }}</button>
        <button @click="box = ''">{{ t('Cancel') }}</button>
      </template>
    </Modal>
  </span>
</template>
