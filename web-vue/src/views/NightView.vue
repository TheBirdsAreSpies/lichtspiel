<script setup lang="ts">
// Movie night (api::movie_night). Without a code: someone signed in chooses the movies and starts it. With a
// code (/night/K7Q2MX, the link or QR code the host shows): anyone joins with just a name — no account —
// and swipes through the same movies, thumbs up or down. The first movie everyone likes is the match; the
// host plays it. With no match once all are through, the most liked are shown.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { api, session } from '../api';
import { fmtDur } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';

interface Film { id: string, title: string, year?: number, summary: string, duration: number, genres: string[], rating?: number, contentRating?: string, poster: string, likes?: number }
interface Night {
  code: string, link: string, qr: string, host: string, people: { name: string, voted: number, done: boolean }[], films: Film[],
  matched: Film | null, done: boolean, top: Film[], me: { name: string, votes: Record<string, boolean> } | null, key?: string,
}

const props = defineProps<{ code?: string }>();
const router = useRouter();
const night = ref<Night | null>(null);
const error = ref('');
const name = ref('');
const busy = ref(false);
// The choices of a new night.
const choice = ref({ unwatched: true, genre: '', section: '', max: '', count: 20 });
const movieSections = computed(() => (session.sections || []).filter(s => s.type === 'movie'));

const store = (code: string) => 'night:' + code.toUpperCase();
const keyOf = (code: string) => { try { return localStorage.getItem(store(code)) || ''; } catch { return ''; } };
const hostOf = (code: string) => { try { return localStorage.getItem(store(code) + ':host') === '1'; } catch { return false; } };
const key = ref(props.code ? keyOf(props.code) : '');
const isHost = computed(() => !!night.value && hostOf(night.value.code) && !!session.me);

let timer = 0;
async function load() {
  if (!props.code) return;
  try {
    night.value = await api<Night>('GET', `/api/night/${encodeURIComponent(props.code)}${key.value ? '?key=' + key.value : ''}`);
    error.value = '';
  } catch (e) { error.value = (e as Error).message; night.value = null; clearInterval(timer); }
}
onMounted(() => {
  if (!props.code) return;
  load();
  // Who joined and how far they are, and the match as soon as it is there.
  timer = window.setInterval(() => { if (!night.value?.matched) load(); }, 2500);
});
onBeforeUnmount(() => clearInterval(timer));
watch(() => props.code, () => { key.value = props.code ? keyOf(props.code) : ''; load(); });

async function start() {
  busy.value = true;
  try {
    const c = choice.value;
    const n = await api<Night>('POST', '/api/night', {
      unwatched: c.unwatched, genre: c.genre.trim(), count: Number(c.count) || 20,
      ...(c.section ? { section: Number(c.section) } : {}), ...(Number(c.max) > 0 ? { max_minutes: Number(c.max) } : {}),
    });
    try { localStorage.setItem(store(n.code), n.key || ''); localStorage.setItem(store(n.code) + ':host', '1'); } catch { /* storage blocked */ }
    router.replace('/night/' + n.code);
  } catch (e) { toast((e as Error).message, 5000); }
  busy.value = false;
}
async function join() {
  if (!props.code || !name.value.trim()) return;
  busy.value = true;
  try {
    const n = await api<Night>('POST', `/api/night/${encodeURIComponent(props.code)}/join`, { name: name.value.trim() });
    key.value = n.key || '';
    try { localStorage.setItem(store(n.code), key.value); } catch { /* storage blocked */ }
    night.value = n;
  } catch (e) { toast((e as Error).message, 5000); }
  busy.value = false;
}

// The next movie without my thumb, and how far I am.
const next = computed(() => (night.value && night.value.me ? night.value.films.find(f => !(f.id in night.value!.me!.votes)) : undefined));
const mine = computed(() => (night.value && night.value.me ? Object.keys(night.value.me.votes).length : 0));
async function vote(like: boolean) {
  const f = next.value;
  if (!f || !night.value) return;
  night.value.me!.votes[f.id] = like; // at once, the answer follows
  drag.value = 0;
  try { night.value = await api<Night>('POST', `/api/night/${night.value.code}/vote`, { key: key.value, id: f.id, like }); } catch (e) { toast((e as Error).message, 5000); }
}
// Swiping the card: right is a thumb up, left down.
const drag = ref(0);
let from: number | null = null;
function down(e: PointerEvent) { from = e.clientX; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }
function move(e: PointerEvent) { if (from !== null) drag.value = e.clientX - from; }
function up() { if (from === null) return; from = null; if (Math.abs(drag.value) > 90) vote(drag.value > 0); else drag.value = 0; }
function keys(e: KeyboardEvent) {
  if (!next.value || (e.target as Element | null)?.closest?.('input, select, textarea')) return;
  if (e.key === 'ArrowRight') vote(true);
  if (e.key === 'ArrowLeft') vote(false);
}
onMounted(() => window.addEventListener('keydown', keys));
onBeforeUnmount(() => window.removeEventListener('keydown', keys));

function play(f: Film) { router.push({ name: 'play', params: { id: f.id } }); }
async function end() {
  if (!night.value) return;
  try { await api('DELETE', `/api/night/${night.value.code}`); } catch { /* over already */ }
  router.replace('/night');
}
async function copy() {
  if (!night.value) return;
  try { await navigator.clipboard.writeText(night.value.link); toast(t('Link copied')); } catch { toast(night.value.link, 8000); }
}
</script>

<template>
  <div class="page night">
    <!-- A new night: what the movies should be. -->
    <template v-if="!code">
      <h1>{{ t('Movie night') }}</h1>
      <p class="dim">{{ t('Everyone on the couch swipes through the same movies on their phone, thumbs up or down — with just a name, no account. The first movie everyone likes is the match.') }}</p>
      <div class="panel night-setup">
        <label class="chk"><input v-model="choice.unwatched" type="checkbox"> {{ t('Only movies I have not seen') }}</label>
        <label v-if="movieSections.length > 1">{{ t('Library') }}
          <select v-model="choice.section"><option value="">{{ t('All') }}</option><option v-for="s in movieSections" :key="s.key" :value="s.key">{{ s.title }}</option></select>
        </label>
        <label>{{ t('Genre') }} <input v-model="choice.genre" type="text" :placeholder="t('any')"></label>
        <label>{{ t('At most (minutes)') }} <input v-model="choice.max" type="number" min="0" step="10" :placeholder="t('any')"></label>
        <label>{{ t('Movies') }}
          <select v-model="choice.count"><option v-for="n in [10, 20, 30, 40]" :key="n" :value="n">{{ n }}</option></select>
        </label>
        <button class="primary" :disabled="busy" @click="start">{{ t('Start the movie night') }}</button>
      </div>
    </template>

    <div v-else-if="error" class="night-center">
      <h1>{{ t('Movie night') }}</h1>
      <p>{{ error }}</p>
      <RouterLink v-if="session.me" to="/night" class="btn">{{ t('Start a new one') }}</RouterLink>
    </div>
    <div v-else-if="!night" class="night-center"><span class="spin"></span></div>

    <!-- Joining: a name is all it takes. -->
    <form v-else-if="!night.me" class="night-center night-join" @submit.prevent="join">
      <h1>{{ t('Movie night') }}</h1>
      <p>{{ t('{host} invites you to choose a movie together.', { host: night.host }) }}</p>
      <input v-model="name" type="text" maxlength="30" autocomplete="nickname" :placeholder="t('Your name')" :aria-label="t('Your name')">
      <button class="primary" :disabled="busy || !name.trim()">{{ t('Join') }}</button>
    </form>

    <template v-else>
      <div class="night-head">
        <h1>{{ t('Movie night') }}</h1>
        <div class="night-people">
          <span v-for="p in night.people" :key="p.name" class="pill" :class="{ done: p.done }">{{ p.name }} · {{ p.voted }}/{{ night.films.length }}</span>
        </div>
      </div>
      <!-- The host: the way in for the others. -->
      <div v-if="isHost && !night.matched" class="panel night-invite">
        <!-- An SVG the server made from the link. -->
        <div class="night-qr" v-html="night.qr"></div>
        <div>
          <p>{{ t('The others scan the code with their phone camera, or open the link:') }}</p>
          <p class="night-link"><a :href="night.link" target="_blank" rel="noopener">{{ night.link }}</a></p>
          <p class="dim">{{ t('Code: {code}', { code: night.code }) }}</p>
          <button class="small" @click="copy">{{ t('Copy the link') }}</button>
          <button class="small" @click="end">{{ t('End') }}</button>
        </div>
      </div>

      <!-- The match. -->
      <div v-if="night.matched" class="night-center night-match">
        <h2>{{ t('It’s a match!') }}</h2>
        <img :src="night.matched.poster + '?w=400'" alt="">
        <h3>{{ night.matched.title }} <span v-if="night.matched.year" class="dim">({{ night.matched.year }})</span></h3>
        <button v-if="isHost" class="primary" @click="play(night.matched)">{{ t('▶ Play') }}</button>
        <p v-else class="dim">{{ t('Everyone likes it. Enjoy the movie!') }}</p>
        <button v-if="isHost" @click="end">{{ t('End') }}</button>
      </div>

      <!-- The card to swipe. -->
      <div v-else-if="next" class="night-deck">
        <div class="night-card" :style="{ transform: `translateX(${drag}px) rotate(${drag / 25}deg)` }" :class="{ yes: drag > 40, no: drag < -40 }"
          @pointerdown="down" @pointermove="move" @pointerup="up" @pointercancel="up">
          <img :src="next.poster + '?w=500'" alt="" draggable="false">
          <div class="night-info">
            <h2>{{ next.title }} <span v-if="next.year" class="dim">({{ next.year }})</span></h2>
            <p class="dim">{{ [fmtDur(next.duration), next.genres.join(', '), next.contentRating].filter(Boolean).join(' · ') }}</p>
            <p class="night-summary">{{ next.summary }}</p>
          </div>
        </div>
        <div class="night-buttons">
          <button class="night-no" :title="t('Not today (←)')" :aria-label="t('Not today')" @click="vote(false)">👎</button>
          <span class="dim">{{ mine + 1 }} / {{ night.films.length }}</span>
          <button class="night-yes" :title="t('Yes, gladly (→)')" :aria-label="t('Yes, gladly')" @click="vote(true)">👍</button>
        </div>
      </div>

      <!-- Through, without a match (yet). -->
      <div v-else class="night-center">
        <template v-if="night.done">
          <h2>{{ t('No movie everyone likes') }}</h2>
          <p v-if="night.top.length" class="dim">{{ t('The most liked:') }}</p>
          <div class="night-top">
            <div v-for="f in night.top" :key="f.id" class="night-topfilm">
              <img :src="f.poster + '?w=200'" alt="">
              <b>{{ f.title }}</b><span class="dim">{{ t('{n} 👍', { n: f.likes || 0 }) }}</span>
              <button v-if="isHost" class="small primary" @click="play(f)">{{ t('▶ Play') }}</button>
            </div>
          </div>
          <RouterLink v-if="isHost" to="/night" class="btn">{{ t('Start a new one') }}</RouterLink>
        </template>
        <template v-else>
          <h2>{{ t('You are through!') }}</h2>
          <p class="dim">{{ t('Waiting for the others…') }}</p>
        </template>
      </div>
    </template>
  </div>
</template>
