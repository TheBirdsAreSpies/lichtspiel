<script setup lang="ts">
// A guest link (api::share, /watch/<code>): one movie or episode for someone without an account. First what it
// is and who sent it, then a small player of its own (the big one needs a sign-in): play, seek, volume, sound,
// subtitles, quality and full screen. "Play" starts a viewing, which counts; its key and the position are kept
// in this browser, so loading the page again goes on without counting anew.
// A file the browser plays is sent as it is; otherwise the server converts it as a stream that starts at the
// place asked for (?offset=), so a jump loads it again from there (as in PlayerView.vue).
// With `room` (/join/<code>, api::guest_room) it is a guest's place in a "Watch together" room: a name to join
// with, then the player follows the room (asked for every 2 s), also on to the next episode of the show; its own
// play, pause and jumps count for everyone where the room lets guests steer, and are not offered where not.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { api } from '../api';
import { CLIENT_CODECS } from '../codecs';
import Icon from '../components/Icon.vue';
import { fmtDateTime, fmtDur, fmtTime } from '../format';
import { t } from '../i18n';
import { audioName, subName } from '../tracks';

interface Sub { n: string, index: number, language?: string, title?: string, forced?: boolean, sdh?: boolean, picture: boolean }
interface Room { position: number, paused: boolean, seq: number, by?: string, control: boolean, elsewhere: boolean, people: string[] }
interface Info {
  title: string, season?: number | null, episode?: number | null, episodeTitle?: string, year?: number, summary: string, duration: number, genres: string[],
  contentRating?: string, from?: string, expiresAt: number, playsLeft?: number | null, poster: string, playing: boolean, key?: string,
  // In a room: what it plays (null: something the link is not for) and where it is (ms).
  item?: number | null, name?: string | null, room?: Room,
  audio?: { index: number, language?: string, codec?: string, channels?: number, title?: string }[], subtitles?: Sub[], parts?: number[],
}
const props = defineProps<{ code: string, room?: boolean }>();
const info = ref<Info | null>(null);
const error = ref('');
const busy = ref(false);
const base = computed(() => (props.room ? '/api/guest-room/' : '/api/share/') + encodeURIComponent(props.code));

const STORE = 'watch:' + props.code;
const kept = (() => { try { return JSON.parse(localStorage.getItem(STORE) || '{}') as { key?: string, at?: number }; } catch { return {}; } })();
const key = ref(kept.key || '');
const guest = ref('');
const rm = ref<Room | null>(null);
const steer = computed(() => !props.room || !!rm.value?.control);
const keep = () => { try { localStorage.setItem(STORE, JSON.stringify({ key: key.value, at: Math.floor(now.value) })); } catch { /* private window */ } };

const video = ref<HTMLVideoElement | null>(null);
const box = ref<HTMLElement | null>(null);
const on = ref(false); // the player shows
const now = ref(props.room ? 0 : kept.at || 0); // the position in the whole movie (s)
const offset = ref(0); // where the stream that plays starts in its file (s)
const partBase = ref(0); // where that file starts in the movie (s)
const part = ref(0);
const paused = ref(true);
const waiting = ref(false);
const muted = ref(false);
const audio = ref(''); // an audio stream's index, '' = the file's first
const sub = ref(-1); // index in subtitles, -1 = none
const quality = ref('original');
const drag = ref<number | null>(null);
const QUALITIES = ['original', '1080p-8', '720p-3', '480p-1.5'];
const duration = computed(() => (info.value?.duration || 0) / 1000);
const parts = computed(() => (info.value?.parts || []).map(ms => ms / 1000));
const split = computed(() => parts.value.length > 1 && parts.value.every(d => d > 0));
const subs = computed(() => info.value?.subtitles || []);
const name = computed(() => {
  const i = info.value; if (!i) return '';
  return i.episodeTitle ? `${i.title} · ${t('S{n}', { n: i.season || 0 })}${t('E{n}', { n: i.episode || 0 })} · ${i.episodeTitle}` : i.title;
});
const facts = computed(() => { const i = info.value; return i ? [i.year, fmtDur(i.duration), i.genres.slice(0, 3).join(', '), i.contentRating].filter(Boolean).join(' · ') : ''; });

async function load() {
  try { info.value = await api<Info>('GET', base.value + (key.value ? '?key=' + key.value : '')); rm.value = info.value.room || null; guest.value = info.value.name || guest.value; }
  catch (e) {
    // The kept viewing is over, the link may still be good: look once more without it.
    if (key.value && !props.room) { key.value = ''; await load(); return; }
    error.value = (e as Error).message;
  }
}
onMounted(load);

// ---- in a room
async function join() {
  busy.value = true;
  try {
    // Loaded by the tap itself, so that the browser lets it play with sound.
    const got = await api<Info>('POST', base.value + '/join', { name: guest.value.trim(), ...(info.value?.playing ? { key: key.value } : {}) });
    key.value = got.key || '';
    keep();
    on.value = true;
    await new Promise(r => setTimeout(r, 0));
    await follow(got, true);
    timer = window.setInterval(poll, 2000);
  } catch (e) { error.value = (e as Error).message; }
  busy.value = false;
}
let timer = 0;
let seq0 = 0; // the room's last change followed
let loaded = 0; // when the video was last fetched
let quiet = 0; // until when what happens here is the room's doing, not the guest's
let fails = 0;
async function poll() {
  let got: Info;
  try { got = await api<Info>('GET', `${base.value}?key=${key.value}&item=${info.value?.item || 0}`); fails = 0; }
  catch (e) {
    // The room is over at once; a short loss of the connection is waited out.
    if ((e as { status?: number }).status !== 404 && ++fails < 5) return;
    clearInterval(timer); video.value?.pause(); on.value = false; error.value = (e as Error).message;
    return;
  }
  if (on.value) await follow(got);
}
async function follow(got: Info, first = false) {
  const r = got.room, v = video.value;
  if (!r || !v) return;
  rm.value = r;
  const other = !!got.item && got.item !== info.value?.item;
  if (got.title) { info.value = got; if (other) { audio.value = ''; sub.value = -1; picture = false; } }
  if (r.elsewhere) { quiet = Date.now() + 2500; v.pause(); if (info.value) info.value.item = null; seq0 = r.seq; return; }
  const want = r.position / 1000;
  const moved = first || other || r.seq > seq0;
  // Far off without a change (the video had to wait for the network): caught up now and then, not all the time.
  const behind = !r.control && !r.paused && Math.abs(now.value - want) > 10 && Date.now() - loaded > 20000;
  seq0 = Math.max(seq0, r.seq);
  if (!moved && !behind) {
    if (!r.control && r.paused !== v.paused && !waiting.value) { quiet = Date.now() + 2000; if (r.paused) v.pause(); else v.play().catch(() => {}); }
    return;
  }
  quiet = Date.now() + 2500;
  if (first || other) { await play(want, r.paused); quiet = Date.now() + 1500; } // (loading may have taken longer)
  else {
    if (Math.abs(now.value - want) > 2) { await seek(want, r.paused); quiet = Date.now() + 1500; }
    if (r.paused) v.pause(); else v.play().catch(() => {});
  }
}
/** The guest played, paused or jumped: the others follow, where the room lets guests steer. */
function tell(isPaused = !!video.value?.paused) {
  if (!props.room || !steer.value || Date.now() < quiet) return;
  api<{ seq: number }>('POST', base.value + '/update', { key: key.value, position: Math.round(now.value * 1000), paused: isPaused })
    .then(r => { seq0 = Math.max(seq0, r.seq); }).catch(() => {});
}

async function start() {
  busy.value = true;
  try {
    info.value = await api<Info>('POST', base.value + '/start', key.value ? { key: key.value } : {});
    key.value = info.value.key || '';
    keep();
    on.value = true;
    await new Promise(r => setTimeout(r, 0));
    await play(duration.value && now.value > duration.value - 30 ? 0 : now.value);
  } catch (e) { error.value = (e as Error).message; }
  busy.value = false;
}

let seq = 0;
async function play(at: number, still = false) {
  const v = video.value; if (!v || !info.value) return;
  const mine = ++seq;
  waiting.value = true;
  loaded = Date.now();
  error.value = '';
  now.value = at;
  let p = 0, from = 0;
  if (split.value) while (p < parts.value.length - 1 && at >= from + parts.value[p]) { from += parts.value[p]; p++; }
  part.value = p; partBase.value = from;
  at = Math.max(0, at - from);
  const s = subs.value[sub.value];
  const q = `quality=${quality.value}` + (CLIENT_CODECS ? `&videoCodecs=${CLIENT_CODECS}` : '') + (audio.value ? `&audio=${audio.value}` : '')
    + (p ? `&part=${p}` : '') + (s && s.picture ? `&subtitle=${s.index}` : '');
  const stream = `${base.value}/${key.value}/stream/`;
  let d: { method: string, allowed: boolean, start: number };
  try { d = await api('GET', `${stream}decision?offset=${at.toFixed(3)}&${q}`); }
  catch (e) { if (mine === seq) { waiting.value = false; error.value = (e as Error).message; } return; }
  if (mine !== seq) return;
  if (!d.allowed) { waiting.value = false; error.value = t('This video cannot be played in this browser.'); return; }
  if (d.method === 'direct') {
    offset.value = 0;
    v.src = `${stream}file?${q}`;
    v.addEventListener('loadedmetadata', () => { v.currentTime = at; }, { once: true });
  } else {
    if (d.method === 'remux' && d.start <= at) at = d.start;
    offset.value = at;
    v.src = `${stream}video.mp4?offset=${at.toFixed(3)}&${q}`;
  }
  subtitle();
  if (still) { v.pause(); waiting.value = false; } else v.play().catch(() => { waiting.value = false; });
}
// A text subtitle as a <track>, moved back by where the stream starts (only with the first file of a split movie).
function subtitle() {
  const v = video.value; if (!v) return;
  v.querySelectorAll('track').forEach(x => x.remove());
  const s = subs.value[sub.value];
  if (!s || s.picture || part.value) return;
  const el = document.createElement('track');
  el.kind = 'subtitles'; el.label = subName({ key: s.n, ...s }, s.index); el.srclang = (s.language || 'und').slice(0, 2);
  el.src = `${base.value}/${key.value}/stream/subtitles/${s.n}${offset.value > 0 ? '?from=' + offset.value.toFixed(3) : ''}`;
  v.append(el);
  el.track.mode = 'showing';
}
let picture = false; // a picture subtitle is burned into what plays
function setSub(e: Event) {
  sub.value = Number((e.target as HTMLSelectElement).value);
  const burned = !!subs.value[sub.value]?.picture;
  if (burned || picture) play(now.value); else subtitle();
  picture = burned;
}
function time() {
  const v = video.value; if (!v || waiting.value && !v.currentTime) return;
  now.value = partBase.value + offset.value + v.currentTime;
  if (Math.abs(now.value - saved) >= 5) { saved = now.value; keep(); }
}
let saved = 0;
function toggle() { const v = video.value; if (!v || !steer.value) return; if (v.paused) v.play().catch(() => {}); else v.pause(); }
function jump(to: number) { if (!steer.value) return; seek(to, !!video.value?.paused); tell(); }
async function seek(to: number, still = false) {
  const v = video.value; if (!v) return;
  to = Math.max(0, Math.min(to, duration.value ? duration.value - 1 : to));
  const inFile = to - partBase.value;
  const same = inFile >= 0 && (!split.value || inFile < parts.value[part.value]);
  // In the file itself the browser jumps; a stream is asked for again from there.
  if (same && offset.value === 0 && v.src.includes('/stream/file')) { v.currentTime = inFile; now.value = to; } else await play(to, still);
}
function ended() {
  if (split.value && part.value < parts.value.length - 1) { play(partBase.value + parts.value[part.value]); return; }
  if (props.room) return; // the room goes on to what follows, or ends
  now.value = 0; keep(); on.value = false; load();
}
function failed() { if (video.value?.getAttribute('src')) { waiting.value = false; error.value = t('This video cannot be played in this browser.'); } }
function full() {
  const v = video.value as (HTMLVideoElement & { webkitEnterFullscreen?: () => void }) | null;
  if (document.fullscreenElement) document.exitFullscreen();
  else if (box.value?.requestFullscreen) box.value.requestFullscreen().catch(() => {});
  else v?.webkitEnterFullscreen?.(); // iPhone: only the video itself
}
const idle = ref(false);
let idleTimer = 0;
function wake() { idle.value = false; clearTimeout(idleTimer); idleTimer = window.setTimeout(() => { idle.value = !paused.value; }, 3000); }
function keys(e: KeyboardEvent) {
  if (!on.value || (e.target as Element | null)?.closest?.('select, input, button')) return;
  if (e.key === ' ') { e.preventDefault(); toggle(); } else if (e.key === 'ArrowLeft') jump(now.value - 10); else if (e.key === 'ArrowRight') jump(now.value + 30); else if (e.key === 'f') full(); else return;
  wake();
}
onMounted(() => window.addEventListener('keydown', keys));
onBeforeUnmount(() => { window.removeEventListener('keydown', keys); clearTimeout(idleTimer); clearInterval(timer); if (on.value) keep(); });
</script>

<template>
  <div v-if="on && info" ref="box" class="watch-player" :class="{ idle }" @pointermove="wake" @pointerdown="wake">
    <video ref="video" playsinline :muted="muted" @click="toggle" @timeupdate="time" @play="paused = false; wake(); tell(false)" @pause="paused = true; keep(); if (!video?.ended) tell(true)"
      @playing="waiting = false" @waiting="waiting = true" @ended="ended" @error="failed"></video>
    <span v-if="waiting" class="spin watch-spin"></span>
    <p v-if="error" class="watch-error">{{ error }}</p>
    <p v-else-if="rm?.elsewhere" class="watch-error">{{ t('The others are watching something this link is not for. You are back in as soon as they return.') }}</p>
    <div class="watch-bar">
      <b class="watch-name">{{ name }}</b><span v-if="rm" class="watch-with"> · {{ t('Watching together: {names}', { names: rm.people.join(', ') }) }}</span>
      <input class="watch-seek" type="range" min="0" :max="Math.max(1, Math.floor(duration))" step="1" :value="drag ?? now" :disabled="!steer" :aria-label="t('Position')"
        @input="drag = Number(($event.target as HTMLInputElement).value)" @change="jump(Number(($event.target as HTMLInputElement).value)); drag = null">
      <div class="watch-row">
        <button v-if="steer" class="iconbtn" :title="paused ? t('Play') : t('Pause')" :aria-label="paused ? t('Play') : t('Pause')" @click="toggle"><Icon :name="paused ? 'play' : 'pause'" /></button>
        <button v-if="steer" class="iconbtn" :title="t('Back 10 seconds')" :aria-label="t('Back 10 seconds')" @click="jump(now - 10)"><Icon name="rew" /></button>
        <button class="iconbtn" :title="t('Mute')" :aria-label="t('Mute')" :aria-pressed="muted" @click="muted = !muted"><Icon :name="muted ? 'mute' : 'vol'" /></button>
        <span class="watch-time">{{ fmtTime(drag ?? now) }} / {{ fmtTime(duration) }}</span>
        <span class="watch-space"></span>
        <select v-if="(info.audio || []).length > 1" v-model="audio" :aria-label="t('Audio')" @change="play(now)">
          <option v-for="(a, i) in info.audio" :key="a.index" :value="i ? String(a.index) : ''">{{ audioName({ kind: 'audio', ...a }) }}</option>
        </select>
        <select v-if="subs.length" :value="sub" :aria-label="t('Subtitles')" @change="setSub">
          <option :value="-1">{{ t('Subtitles') }}: {{ t('Off') }}</option>
          <option v-for="(s, i) in subs" :key="s.n" :value="i">{{ subName({ key: s.n, ...s }, i) }}</option>
        </select>
        <select v-model="quality" :aria-label="t('Quality')" @change="play(now)">
          <option v-for="q in QUALITIES" :key="q" :value="q">{{ q === 'original' ? t('Original quality') : q.split('-')[0] }}</option>
        </select>
        <button class="iconbtn" :title="t('Full screen')" :aria-label="t('Full screen')" @click="full"><Icon name="full" /></button>
      </div>
    </div>
  </div>

  <div v-else class="page watch">
    <div v-if="error" class="night-center"><h1>Lichtspiel</h1><p>{{ error }}</p></div>
    <div v-else-if="!info" class="night-center"><span class="spin"></span></div>
    <div v-else class="watch-card">
      <img v-if="info.item !== null" :src="info.poster + (room ? '&' : '?') + 'w=500'" alt="">
      <div>
        <p v-if="info.from" class="dim">{{ room ? t('{name} invites you to watch together:', { name: info.from }) : t('{name} invites you to watch:', { name: info.from }) }}</p>
        <h1>{{ name }}</h1>
        <p class="dim">{{ facts }}</p>
        <p>{{ info.summary }}</p>
        <form v-if="room" class="watch-join" @submit.prevent="join">
          <p v-if="info.item === null" class="dim">{{ t('The others are watching something this link is not for. You are back in as soon as they return.') }}</p>
          <template v-else>
            <input v-if="!info.playing" v-model="guest" maxlength="30" autocomplete="nickname" :placeholder="t('Your name')" :aria-label="t('Your name')">
            <button class="primary" :disabled="busy || !guest.trim()">{{ t('Join') }}</button>
          </template>
          <p v-if="info.room?.people.length" class="dim small">{{ t('Watching together: {names}', { names: info.room.people.join(', ') }) }}</p>
        </form>
        <button v-else class="primary" :disabled="busy" @click="start">{{ now > 30 ? t('Continue at {time}', { time: fmtTime(now) }) : t('▶ Play') }}</button>
        <p v-if="!room" class="dim small">
          {{ t('The link works until {date}.', { date: fmtDateTime(info.expiresAt) }) }}
          <template v-if="!info.playing && info.playsLeft === 1">{{ t('It can be started once; then you have 12 hours to watch to the end.') }}</template>
          <template v-else-if="!info.playing && info.playsLeft">{{ t('It can be started {n} more times, each for 12 hours.', { n: info.playsLeft }) }}</template>
        </p>
      </div>
    </div>
  </div>
</template>
