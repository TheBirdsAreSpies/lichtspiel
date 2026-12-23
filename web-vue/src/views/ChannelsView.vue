<script setup lang="ts">
// Own channels (GET /api/channels): a programme that runs on its own from a show, a collection or a genre, like
// television. Each channel shows what is on now (how far it is) and next; switching on joins it at its place
// and the player goes on with what follows. "Programme" opens the guide of the next hours. Admins make,
// change and remove channels here.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { api, get, picture, session, type Item } from '../api';
import { fmtClock } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';
import { airQuery } from '../onAir';
import Modal from '../components/Modal.vue';
import Skeleton from '../components/Skeleton.vue';

interface Slot { start: number, end: number, offset: number, item: Item }
interface Channel { id: number, name: string, source: 'show' | 'collection' | 'genre', value: string, section: number | null, shuffle: boolean, pause?: number, label: string, now: Slot | null, next: Slot | null, guide?: Slot[] }

const router = useRouter();
const channels = ref<Channel[] | null>(null);
const canEdit = ref(false);
// "On now" as cards, or the TV guide: all channels under one another, the time along the top (kept in this browser).
const view = ref<'now' | 'guide'>((() => { try { return localStorage.getItem('channelView') === 'guide' ? 'guide' : 'now'; } catch { return 'now'; } })());
function setView(v: 'now' | 'guide') {
  view.value = v;
  try { localStorage.setItem('channelView', v); } catch { /* storage blocked */ }
  load();
}
const error = ref('');
// The server's clock against this one: the bars move on between loads.
let skew = 0;
const tick = ref(Date.now());
let timer = 0;
const loading = ref(false);
async function load() {
  loading.value = true;
  try {
    const r = await get<{ channels: Channel[], now: number, can_edit: boolean }>('/api/channels' + (view.value === 'guide' ? '?hours=' + GUIDE_HOURS : ''));
    skew = r.now - Date.now(); channels.value = r.channels; canEdit.value = r.can_edit; error.value = '';
  } catch (e) { error.value = (e as Error).message; channels.value = channels.value || []; }
  loading.value = false;
}
onMounted(() => {
  load();
  // Every 15 s the bars; when a title is over, what is on now from the server.
  timer = window.setInterval(() => {
    tick.value = Date.now();
    if ((channels.value || []).some(c => c.now && c.now.end <= tick.value + skew)) load();
  }, 15000);
});
onBeforeUnmount(() => clearInterval(timer));

const serverNow = () => tick.value + skew;
const clock = (ms: number) => fmtClock(new Date(ms - skew));
const share = (s: Slot) => Math.min(100, Math.max(0, ((serverNow() - s.start) / (s.end - s.start)) * 100));
const poster = (i: Item) => picture(i.type === 'episode' ? i.grandparentThumb || i.thumb : i.thumb, 160);
// A wide picture: the episode's own, a movie's background; without one its poster.
const scene = (i: Item) => picture((i.type === 'episode' ? i.thumb : `/library/metadata/${i.id}/art?v=${i.updatedAt || 0}`), 320);
function sceneFailed(e: Event, i: Item) {
  const img = e.target as HTMLImageElement, other = poster(i);
  if (other && !img.dataset.other) { img.dataset.other = '1'; img.src = other; } else img.style.visibility = 'hidden';
}
const titleOf = (i: Item) => (i.type === 'episode' ? i.grandparentTitle || i.title : i.title);
const lineOf = (i: Item) => (i.type === 'episode' ? `${t('S{n}', { n: i.parentIndex || 0 })}${t('E{n}', { n: i.index || 0 })} · ${i.title}` : i.year ? String(i.year) : '');
const fullName = (i: Item) => [titleOf(i), i.type === 'episode' ? lineOf(i) : ''].filter(Boolean).join(' · ');
const SOURCES = computed(() => ({ show: t('Show'), collection: t('Collection'), genre: t('Genre') }));
const what = (c: Channel) => `${SOURCES.value[c.source]}: ${c.label}${c.shuffle ? ' · ' + t('shuffled') : ''}`;

// Switching on: what is on right now, from where it is.
async function watchNow(c: Channel) {
  try {
    const r = await get<{ channel: Channel, now: number }>(`/api/channels/${c.id}?hours=1`);
    const now = r.channel.now;
    if (!now) { toast(t('Nothing is on here for you')); return; }
    router.push({ name: 'play', params: { id: String(now.item.id) }, query: { channel: String(c.id), t: String(Math.floor(now.offset / 1000)), ...airQuery(now, r.now) } });
  } catch (e) { toast((e as Error).message, 5000); }
}

// The TV guide: from the last half hour on, so many pixels a minute.
const GUIDE_HOURS = 12, PX = 5, HALF = 30 * 60000;
// (By this clock's half hours, also where the time zone is a quarter of an hour off.)
const guideFrom = computed(() => { const d = new Date(tick.value); d.setMinutes(d.getMinutes() < 30 ? 0 : 30, 0, 0); return d.getTime() + skew; });
const guideWidth = (GUIDE_HOURS * 60) * PX;
const x = (ms: number) => Math.min(guideWidth, Math.max(0, ((ms - guideFrom.value) / 60000) * PX));
const hours = computed(() => Array.from({ length: GUIDE_HOURS * 2 }, (_, i) => guideFrom.value + i * HALF));
// (Until the hours are loaded at least what is on now and next.)
const hoursOf = (c: Channel) => c.guide || [c.now, c.next].filter(s => !!s);
const blocks = (c: Channel) => hoursOf(c).filter(s => s.end > guideFrom.value && x(s.end) - x(s.start) > 2);
const isOn = (s: Slot) => s.start <= serverNow() && s.end > serverNow();
// The break before a slot (after the one before it, or going on right now): from when; 0 when there is none.
function breakFrom(list: Slot[], i: number) {
  const from = i ? list[i - 1].end : serverNow();
  return list[i].start - from > 20000 || (!i && list[i].start > from) ? from : 0;
}
const tipOf = (s: Slot) => `${clock(s.start)}–${clock(s.end)} · ${fullName(s.item)}`;
function openSlot(c: Channel, s: Slot) {
  if (isOn(s)) watchNow(c); else router.push({ name: 'item', params: { id: String(s.item.id) } });
}

// The programme of the next hours.
const guide = ref<Channel | null>(null);
async function openGuide(c: Channel) {
  try { guide.value = (await get<{ channel: Channel }>(`/api/channels/${c.id}?hours=12`)).channel; } catch (e) { toast((e as Error).message, 5000); }
}

// ---- making and changing a channel (admins)
interface Sources { shows: { id: number, title: string, year?: number, section: number }[], collections: string[], genres: string[] }
const editing = ref<{ id: number | null, name: string, source: Channel['source'], value: string, section: string, shuffle: boolean, pause: number, error: string } | null>(null);
const sources = ref<Sources | null>(null);
const libraries = computed(() => session.sections.filter(s => ['movie', 'show', 'other'].includes(s.type)));
async function loadSources() {
  const e = editing.value; if (!e) return;
  sources.value = null;
  try { sources.value = await get<Sources>('/api/channels/sources' + (e.section && e.source !== 'show' ? '?section=' + e.section : '')); } catch (err) { e.error = (err as Error).message; }
}
function edit(c?: Channel) {
  editing.value = c ? { id: c.id, name: c.name, source: c.source, value: c.value, section: c.section ? String(c.section) : '', shuffle: c.shuffle, pause: c.pause || 0, error: '' }
    : { id: null, name: '', source: 'show', value: '', section: '', shuffle: false, pause: 0, error: '' };
  loadSources();
}
const choices = computed<{ value: string, label: string }[]>(() => {
  const s = sources.value, e = editing.value; if (!s || !e) return [];
  if (e.source === 'show') return s.shows.map(x => ({ value: String(x.id), label: x.year ? `${x.title} (${x.year})` : x.title }));
  return (e.source === 'collection' ? s.collections : s.genres).map(x => ({ value: x, label: x }));
});
function setSource(v: Channel['source']) { const e = editing.value; if (!e) return; e.source = v; e.value = ''; loadSources(); }
function setSection(v: string) { const e = editing.value; if (!e) return; e.section = v; loadSources(); }
function setValue(v: string) {
  const e = editing.value; if (!e) return;
  // A new channel is named after what it shows, until a name is typed.
  const old = choices.value.find(c => c.value === e.value)?.label.replace(/ \(\d{4}\)$/, '');
  if (!e.name || e.name === old) e.name = choices.value.find(c => c.value === v)?.label.replace(/ \(\d{4}\)$/, '') || e.name;
  e.value = v;
}
async function save() {
  const e = editing.value; if (!e) return;
  if (!e.value) { e.error = t('Choose what it shows'); return; }
  const body = { name: e.name.trim(), source: e.source, value: e.value, section: e.source !== 'show' && e.section ? Number(e.section) : null, shuffle: e.shuffle, pause: e.source === 'show' ? 0 : e.pause };
  try {
    await api(e.id ? 'PATCH' : 'POST', e.id ? `/api/channels/${e.id}` : '/api/channels', body);
    toast(e.id ? t('Saved') : t('“{name}” is on air', { name: body.name }));
    editing.value = null; load();
  } catch (err) { e.error = (err as Error).message; }
}
// Suggestions: channels from what the library has most of, all ticked; one click makes them.
interface Suggestion { name: string, source: Channel['source'], value: string, shuffle: boolean, count: number }
const suggested = ref<{ list: Suggestion[], picked: number[], busy: boolean } | null>(null);
async function suggest() {
  try {
    const list = (await get<{ suggestions: Suggestion[] }>('/api/channels/suggestions')).suggestions;
    if (!list.length) { toast(t('No more suggestions: the channels for what the library has most of are there already')); return; }
    suggested.value = { list, picked: list.map((_, i) => i), busy: false };
  } catch (e) { toast((e as Error).message, 5000); }
}
const countOf = (s: Suggestion) => (s.source === 'show' ? t('{n} episodes', { n: s.count }) : t('{n} movies', { n: s.count }));
async function makeSuggested() {
  const s = suggested.value; if (!s) return;
  s.busy = true;
  let made = 0;
  for (const i of s.picked) {
    const x = s.list[i];
    try { await api('POST', '/api/channels', { name: x.name, source: x.source, value: x.value, section: null, shuffle: x.shuffle }); made++; } catch { /* left out */ }
  }
  suggested.value = null;
  toast(t('{n} channels are on air', { n: made }));
  load();
}
const removing = ref<Channel | null>(null);
async function remove() {
  const c = removing.value; if (!c) return;
  removing.value = null;
  try { await api('DELETE', `/api/channels/${c.id}`); toast(t('“{name}” was removed', { name: c.name })); } catch (e) { toast((e as Error).message, 5000); }
  load();
}
</script>

<template>
  <div>
    <h1>{{ t('TV channels') }}</h1>
    <p class="dim">{{ t('Programmes that run on their own, like television: switch on and you join what is on now. Watching here leaves no resume point.') }}</p>
    <div v-if="canEdit" class="bar-tools ch-tools">
      <button class="primary" @click="edit()">{{ t('New channel') }}</button>
      <button :title="t('Channels from what the library has most of, made with one click')" @click="suggest">{{ t('Suggestions') }}</button>
    </div>
    <div v-if="channels && channels.length" class="seg ch-view">
      <button :class="{ on: view === 'now' }" :aria-pressed="view === 'now'" @click="setView('now')">{{ t('On now') }}</button>
      <button :class="{ on: view === 'guide' }" :aria-pressed="view === 'guide'" @click="setView('guide')">{{ t('TV guide') }}</button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <Skeleton v-if="!channels" kind="cards" :n="6" />
    <p v-else-if="!channels.length && !error" class="empty">{{ canEdit ? t('No channels yet. Make one from a show, a collection or a genre, or take the suggestions.') : t('No channels yet.') }}</p>
    <div v-if="view === 'guide' && channels && channels.length" class="panel epg" :class="{ busy: loading && !channels.some(c => c.guide) }" tabindex="0" role="region" :aria-label="t('TV guide')">
      <div class="epg-row epg-head">
        <div class="epg-name"></div>
        <div class="epg-line" :style="{ width: guideWidth + 'px' }"><span v-for="h in hours" :key="h" :style="{ left: x(h) + 'px' }">{{ clock(h) }}</span></div>
      </div>
      <div v-for="c in channels" :key="c.id" class="epg-row">
        <button class="epg-name" :disabled="!c.now" :title="t('Watch {name}', { name: c.name })" @click="watchNow(c)">{{ c.name }}</button>
        <div class="epg-line" :style="{ width: guideWidth + 'px' }">
          <button v-for="s in blocks(c)" :key="s.start" class="epg-slot" :class="{ on: isOn(s) }" :title="tipOf(s)" :style="{ left: x(s.start) + 'px', width: x(s.end) - x(s.start) - 3 + 'px' }" @click="openSlot(c, s)">
            <span><img v-if="x(s.end) - x(s.start) > 140 && poster(s.item)" :src="poster(s.item)" alt="" loading="lazy" @error="($event.target as HTMLElement).remove()"><span><b>{{ titleOf(s.item) }}</b><small>{{ clock(s.start) }}<template v-if="lineOf(s.item)"> · {{ lineOf(s.item) }}</template></small></span></span>
          </button>
          <template v-for="(s, i) in hoursOf(c)" :key="'b' + s.start">
            <span v-if="breakFrom(hoursOf(c), i)" class="epg-break" :title="t('Break')" :style="{ left: x(breakFrom(hoursOf(c), i)) + 'px', width: Math.max(0, x(s.start) - x(breakFrom(hoursOf(c), i)) - 3) + 'px' }"><template v-if="s.start - breakFrom(hoursOf(c), i) > 8 * 60000">{{ t('Break') }}</template></span>
          </template>
          <span v-if="!c.now" class="epg-none dim small">{{ t('Nothing is on here for you') }}</span>
          <i class="epg-now" :style="{ left: x(serverNow()) + 'px' }"></i>
        </div>
      </div>
    </div>
    <div v-else class="ch-grid">
      <section v-for="c in channels || []" :key="c.id" class="panel ch">
        <button class="ch-main" :disabled="!c.now" :aria-label="t('Watch {name}', { name: c.name })" @click="watchNow(c)">
          <img v-if="c.now" :src="poster(c.now.item)" alt="" loading="lazy">
          <div class="ch-text">
            <div class="ch-name">{{ c.name }}</div>
            <template v-if="c.now">
              <div class="ch-now">{{ titleOf(c.now.item) }}</div>
              <div v-if="lineOf(c.now.item)" class="dim small">{{ lineOf(c.now.item) }}</div>
              <div v-if="c.now.start > serverNow()" class="small">{{ t('Break · on again at {time}', { time: clock(c.now.start) }) }}</div>
              <template v-else>
                <div class="ch-bar"><span :style="{ width: share(c.now) + '%' }"></span></div>
                <div class="dim small">{{ clock(c.now.start) }}–{{ clock(c.now.end) }}</div>
              </template>
            </template>
            <div v-else class="dim">{{ t('Nothing is on here for you') }}</div>
          </div>
          <span v-if="c.now" class="ch-play" aria-hidden="true">▶</span>
        </button>
        <div class="ch-foot">
          <span v-if="c.next" class="dim small ch-next">{{ t('Then {time}: {title}', { time: clock(c.next.start), title: fullName(c.next.item) }) }}</span>
          <span class="ch-actions">
            <button class="linkbtn" @click="openGuide(c)">{{ t('Programme') }}</button>
            <template v-if="canEdit">
              <button class="linkbtn" :title="what(c)" @click="edit(c)">{{ t('Change') }}</button>
              <button class="linkbtn" @click="removing = c">{{ t('Remove') }}</button>
            </template>
          </span>
        </div>
      </section>
    </div>

    <Modal v-if="guide" :title="t('Programme of {name}', { name: guide.name })" @close="guide = null">
      <ol class="ch-guide">
        <template v-for="(s, i) in guide.guide || []" :key="s.start">
        <li v-if="breakFrom(guide.guide!, i)" class="ch-pause"><span class="ch-time">{{ clock(breakFrom(guide.guide!, i)) }}</span>{{ t('Break') }}</li>
        <li :class="{ on: isOn(s) }">
          <span class="ch-time">{{ clock(s.start) }}</span>
          <img :src="scene(s.item)" alt="" loading="lazy" @error="sceneFailed($event, s.item)">
          <span class="ch-what"><b>{{ titleOf(s.item) }}</b><small v-if="lineOf(s.item)">{{ lineOf(s.item) }}</small>
            <small>{{ t('until {time}', { time: clock(s.end) }) }}</small><span v-if="isOn(s)" class="ch-bar"><span :style="{ width: share(s) + '%' }"></span></span></span>
          <span v-if="isOn(s)" class="ch-live">{{ t('Now') }}</span>
        </li>
        </template>
      </ol>
      <template #actions><button class="primary" @click="watchNow(guide); guide = null">{{ t('Switch on') }}</button><button @click="guide = null">{{ t('Close') }}</button></template>
    </Modal>

    <Modal v-if="editing" :title="editing.id ? t('Change channel') : t('New channel')" @close="editing = null">
      <div class="form-grid">
        <label>{{ t('Shows') }}
          <select :value="editing.source" @change="setSource(($event.target as HTMLSelectElement).value as Channel['source'])">
            <option value="show">{{ t('A show: its episodes') }}</option>
            <option value="collection">{{ t('A collection') }}</option>
            <option value="genre">{{ t('A genre') }}</option>
          </select>
        </label>
        <label v-if="editing.source !== 'show'">{{ t('Library') }}
          <select :value="editing.section" @change="setSection(($event.target as HTMLSelectElement).value)">
            <option value="">{{ t('All libraries') }}</option>
            <option v-for="s in libraries" :key="s.id" :value="String(s.id)">{{ s.title }}</option>
          </select>
        </label>
        <label>{{ editing.source === 'show' ? t('Show') : editing.source === 'collection' ? t('Collection') : t('Genre') }}
          <select :value="editing.value" :disabled="!sources" @change="setValue(($event.target as HTMLSelectElement).value)">
            <option value="" disabled>{{ sources ? t('Choose…') : t('Loading…') }}</option>
            <option v-for="o in choices" :key="o.value" :value="o.value">{{ o.label }}</option>
          </select>
        </label>
        <label v-if="editing.source !== 'show'">{{ t('Break after each movie') }}
          <select v-model.number="editing.pause">
            <option :value="0">{{ t('No break') }}</option>
            <option v-for="n in [3, 5, 10]" :key="n" :value="n">{{ t('{n} minutes', { n }) }}</option>
          </select>
        </label>
        <label>{{ t('Name') }}<input v-model="editing.name" maxlength="60"></label>
      </div>
      <label class="block"><input v-model="editing.shuffle" type="checkbox"> {{ t('Shuffle: a new order each time round') }}</label>
      <p v-if="editing.error" class="err">{{ editing.error }}</p>
      <template #actions><button class="primary" @click="save">{{ t('Save') }}</button><button @click="editing = null">{{ t('Cancel') }}</button></template>
    </Modal>

    <Modal v-if="suggested" :title="t('Suggested channels')" @close="suggested = null">
      <p class="dim">{{ t('From what the library has most of. Untick what you do not want; each can be changed later.') }}</p>
      <div class="checks">
        <label v-for="(x, i) in suggested.list" :key="x.source + ':' + x.value">
          <input v-model="suggested.picked" type="checkbox" :value="i">
          <b>{{ x.name }}</b> <span class="dim small">{{ SOURCES[x.source] }} · {{ countOf(x) }}<template v-if="x.shuffle"> · {{ t('shuffled') }}</template></span>
        </label>
      </div>
      <template #actions>
        <button class="primary" :disabled="suggested.busy || !suggested.picked.length" @click="makeSuggested">{{ t('Make {n}', { n: suggested.picked.length }) }}</button>
        <button @click="suggested = null">{{ t('Cancel') }}</button>
      </template>
    </Modal>

    <Modal v-if="removing" :title="t('Remove “{name}”?', { name: removing.name })" @close="removing = null">
      <p class="dim">{{ t('Only the channel goes; the movies and episodes stay.') }}</p>
      <template #actions><button class="danger" @click="remove">{{ t('Remove') }}</button><button @click="removing = null">{{ t('Cancel') }}</button></template>
    </Modal>
  </div>
</template>
