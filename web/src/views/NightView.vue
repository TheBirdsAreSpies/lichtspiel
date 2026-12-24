<script setup lang="ts">
// Movie night (api::movie_night). Without a code: someone signed in chooses what to pick from (movies, shows
// or both, a genre from the ones there are, at most so long) and starts it. With a code (/night/K7Q2MX, the
// link or QR code the host shows): anyone joins with just a name — no account — and swipes through the same
// titles, thumbs up or down; a thumb can be taken back, a title skipped for later. The first one everyone
// likes is the match; the host plays it. With no match once all are through, the most liked are shown.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { api, ApiError, session } from '../api';
import Icon from '../components/Icon.vue';
import { fmtDur } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';

interface Film {
  id: string, title: string, year?: number, type?: 'movie' | 'show', episodes?: number, summary: string, tagline?: string, directors?: string[], cast?: { name: string, role: string }[], duration: number, genres: string[],
  rating?: number, contentRating?: string, poster: string, likes?: number,
}
interface Night {
  code: string, link: string, qr: string, host: string, people: { name: string, voted: number, done: boolean, away?: boolean }[], films: Film[],
  matched: Film | null, done: boolean, top: Film[], me: { name: string, votes: Record<string, boolean> } | null, key?: string,
}
type Kind = 'movie' | 'show' | 'both';

const props = defineProps<{ code?: string }>();
const router = useRouter();
const night = ref<Night | null>(null);
const error = ref('');
const name = ref('');
const busy = ref(false);

// The choices of a new night, and what there is to choose from with them (GET /api/night).
const choice = ref({ kind: 'movie' as Kind, unwatched: true, genre: '', section: '', age: '', from: '', to: '', max: '', count: 20 });
const AGES = ['0', '6', '12', '16'];
const KINDS: [Kind, string][] = [['movie', 'Movies'], ['show', 'Shows'], ['both', 'Movies & shows']];
const MINUTES = [90, 105, 120, 150];
// When it was released: quick choices, or two years typed (one of them is enough).
const THIS_YEAR = new Date().getFullYear();
const YEARS: [string, number, number][] = [[t('any'), 0, 0], [t('This year'), THIS_YEAR, THIS_YEAR],
  ...[2020, 2010, 2000, 1990, 1980].map((y): [string, number, number] => [t('{n}s', { n: y }), y, y + 9]), [t('Before {y}', { y: 1980 }), 0, 1979]];
const yearOf = (v: string | number) => { const n = Number(v); return n >= 1870 && n < 2200 ? n : 0; }; // not while it is being typed
const yearFrom = computed(() => yearOf(choice.value.from)), yearTo = computed(() => yearOf(choice.value.to));
function setYears(from: number, to: number) { choice.value.from = from ? String(from) : ''; choice.value.to = to ? String(to) : ''; }
const years = () => ({ ...(yearFrom.value ? { year_from: yearFrom.value } : {}), ...(yearTo.value ? { year_to: yearTo.value } : {}) });
const choices = ref<{ count: number, genres: { name: string, count: number }[] } | null>(null);
const sections = computed(() => (session.sections || []).filter(s => choice.value.kind === 'both' ? s.type === 'movie' || s.type === 'show' : s.type === choice.value.kind));
async function loadChoices() {
  if (props.code || !session.me) return;
  const c = choice.value;
  if (c.section && !sections.value.some(s => String(s.key) === String(c.section))) c.section = '';
  const q = new URLSearchParams({ kind: c.kind, unwatched: c.unwatched ? '1' : '0', ...(c.section ? { section: String(c.section) } : {}), ...(c.age ? { max_age: c.age } : {}) });
  for (const [k, v] of Object.entries(years())) q.set(k, String(v));
  try {
    choices.value = await api('GET', '/api/night?' + q);
    if (c.genre && !choices.value!.genres.some(g => g.name === c.genre)) c.genre = '';
  } catch { choices.value = null; }
}
watch(() => [choice.value.kind, choice.value.unwatched, choice.value.section, choice.value.age, yearFrom.value, yearTo.value], loadChoices);
onMounted(loadChoices);
const maxNum = computed(() => Number(choice.value.max) || 0);
function setMax(m: number) { choice.value.max = m ? String(m) : ''; }

const store = (code: string) => 'night:' + code.toUpperCase();
const keyOf = (code: string) => { try { return localStorage.getItem(store(code)) || ''; } catch { return ''; } };
const hostOf = (code: string) => { try { return localStorage.getItem(store(code) + ':host') === '1'; } catch { return false; } };
const key = ref(props.code ? keyOf(props.code) : '');
const isHost = computed(() => !!night.value && hostOf(night.value.code) && !!session.me);

// The QR code and link for the others: open until someone has joined or the first card is done,
// then folded away (and open again by hand).
const inviteOpen = ref(true);
let begun = false;
function begin() { if (!begun) { begun = true; inviteOpen.value = false; } }
watch(() => night.value?.people.length || 0, (n, before) => { if (n > 1 && (before || 0) <= 1) inviteOpen.value = false; });

let timer = 0;
async function load() {
  if (!props.code) return;
  try {
    const first = !night.value;
    night.value = await api<Night>('GET', `/api/night/${encodeURIComponent(props.code)}${key.value ? '?key=' + key.value : ''}`);
    // Coming back to a night others joined already, or with thumbs of one's own: folded.
    if (first && night.value.people.length > 1) inviteOpen.value = false;
    if (first && Object.keys(night.value.me?.votes || {}).length) begin();
    error.value = '';
  } catch (e) {
    // A phone just woken up may not be online yet: asked again, and what is on the screen stays.
    if (night.value && !(e instanceof ApiError)) return;
    error.value = (e as Error).message;
    night.value = null;
    clearInterval(timer);
  }
}
onMounted(() => {
  if (!props.code) return;
  load();
  // Who joined and how far they are, and the match as soon as it is there.
  timer = window.setInterval(() => { if (!night.value?.matched) load(); }, 2500);
});
// Back from another app or a dark screen: taking part again at once.
function woken() { if (!document.hidden && night.value && !night.value.matched) load(); }
onMounted(() => document.addEventListener('visibilitychange', woken));
onBeforeUnmount(() => { clearInterval(timer); document.removeEventListener('visibilitychange', woken); });
watch(() => props.code, () => { key.value = props.code ? keyOf(props.code) : ''; load(); });

async function start() {
  busy.value = true;
  try {
    const c = choice.value;
    const n = await api<Night>('POST', '/api/night', {
      kind: c.kind, unwatched: c.unwatched, genre: c.genre, count: Number(c.count) || 20,
      ...(c.section ? { section: Number(c.section) } : {}), ...(c.age ? { max_age: Number(c.age) } : {}), ...years(), ...(maxNum.value > 0 ? { max_minutes: maxNum.value } : {}),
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

// The next title without my thumb: one taken back first, then in the night's order, the skipped ones last
// (in the order they were skipped). History: my thumbs in the order given, for the back button.
const skipped = ref<string[]>([]);
const history = ref<string[]>([]);
const front = ref('');
const votes = computed(() => night.value?.me?.votes || {});
const next = computed(() => {
  const n = night.value;
  if (!n || !n.me) return undefined;
  const open = n.films.filter(f => !(f.id in votes.value));
  return open.find(f => f.id === front.value) || open.find(f => !skipped.value.includes(f.id))
    || skipped.value.map(id => open.find(f => f.id === id)).find(Boolean);
});
const mine = computed(() => Object.keys(votes.value).length);
async function vote(like: boolean) {
  const f = next.value;
  if (!f || !night.value) return;
  begin();
  night.value.me!.votes[f.id] = like; // at once, the answer follows
  history.value = [...history.value.filter(id => id !== f.id), f.id];
  skipped.value = skipped.value.filter(id => id !== f.id);
  front.value = '';
  drag.value = 0;
  try { night.value = await api<Night>('POST', `/api/night/${night.value.code}/vote`, { key: key.value, id: f.id, like }); } catch (e) { toast((e as Error).message, 5000); }
}
function skip() {
  const f = next.value;
  if (!f) return;
  begin();
  skipped.value = [...skipped.value.filter(id => id !== f.id), f.id];
  front.value = '';
  drag.value = 0;
}
// Back: the last thumb taken back (after a reload: the last of the night's order with one).
const last = computed(() => [...history.value].reverse().find(id => id in votes.value)
  || [...(night.value?.films || [])].reverse().find(f => f.id in votes.value)?.id || '');
async function back() {
  const id = last.value;
  if (!id || !night.value || night.value.matched) return;
  delete night.value.me!.votes[id];
  history.value = history.value.filter(x => x !== id);
  front.value = id;
  drag.value = 0;
  try { night.value = await api<Night>('POST', `/api/night/${night.value.code}/vote`, { key: key.value, id, undo: true }); } catch (e) { toast((e as Error).message, 5000); }
}
// Swiping the card: right is a thumb up, left down.
const drag = ref(0);
let from: number | null = null;
function down(e: PointerEvent) { from = e.clientX; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }
function move(e: PointerEvent) { if (from !== null) drag.value = e.clientX - from; }
function up() { if (from === null) return; from = null; if (Math.abs(drag.value) > 90) vote(drag.value > 0); else drag.value = 0; }
function keys(e: KeyboardEvent) {
  if ((e.target as Element | null)?.closest?.('input, select, textarea')) return;
  if (e.key === 'Backspace' && last.value && !night.value?.matched) back();
  if (!next.value) return;
  if (e.key === 'ArrowRight') vote(true);
  if (e.key === 'ArrowLeft') vote(false);
  if (e.key === 'ArrowDown') skip();
}
onMounted(() => window.addEventListener('keydown', keys));
onBeforeUnmount(() => window.removeEventListener('keydown', keys));

// What the card says under the title: a movie's length, a show's episodes and their length.
function facts(f: Film) {
  const show = f.type === 'show';
  return [show ? t('TV show') : '', show && f.episodes ? t('{n} episodes', { n: f.episodes }) : '',
    f.duration ? (show ? t('{d} per episode', { d: fmtDur(f.duration) }) : fmtDur(f.duration)) : '',
    f.genres.join(', '), f.contentRating].filter(Boolean).join(' · ');
}
// "More" under the thumbs: the whole plot and the cast. It stays open from one title to the next.
const more = ref(false);
// A movie plays; a show opens on its page (to pick the episode).
function play(f: Film) {
  if (f.type === 'show') router.push({ name: 'item', params: { id: f.id } });
  else router.push({ name: 'play', params: { id: f.id } });
}
const playText = (f: Film) => (f.type === 'show' ? t('Open the show') : t('▶ Play'));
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
    <!-- A new night: what to choose from. -->
    <template v-if="!code">
      <h1>{{ t('Movie night') }}</h1>
      <p class="dim">{{ t('Everyone on the couch swipes through the same movies on their phone, thumbs up or down — with just a name, no account. The first movie everyone likes is the match.') }}</p>
      <div class="panel night-setup">
        <div class="night-field">
          <span>{{ t('Choose from') }}</span>
          <div class="seg night-seg">
            <button v-for="[k, label] in KINDS" :key="k" type="button" :class="{ on: choice.kind === k }" @click="choice.kind = k">{{ t(label) }}</button>
          </div>
        </div>
        <label class="chk"><input v-model="choice.unwatched" type="checkbox"> {{ t('Only what I have not seen yet') }}</label>
        <label v-if="sections.length > 1">{{ t('Library') }}
          <select v-model="choice.section"><option value="">{{ t('All') }}</option><option v-for="s in sections" :key="s.key" :value="s.key">{{ s.title }}</option></select>
        </label>
        <label>{{ t('Genre') }}
          <select v-model="choice.genre">
            <option value="">{{ t('any') }}</option>
            <option v-for="g in choices?.genres || []" :key="g.name" :value="g.name">{{ g.name }} ({{ g.count }})</option>
          </select>
        </label>
        <div class="night-field">
          <span>{{ t('Released') }}</span>
          <div class="seg night-seg night-years">
            <button v-for="[label, a, b] in YEARS" :key="label" type="button" :class="{ on: yearFrom === a && yearTo === b }" @click="setYears(a, b)">{{ label }}</button>
          </div>
          <div class="night-minutes">
            <input v-model="choice.from" class="num" type="text" inputmode="numeric" maxlength="4" :placeholder="t('from')" :aria-label="t('From year')"> –
            <input v-model="choice.to" class="num" type="text" inputmode="numeric" maxlength="4" :placeholder="t('to')" :aria-label="t('To year')">
          </div>
        </div>
        <div class="night-field">
          <span>{{ t('Age rating up to (titles without one are left out)') }}</span>
          <div class="seg night-seg night-age">
            <button type="button" :class="{ on: !choice.age }" @click="choice.age = ''">{{ t('any') }}</button>
            <button v-for="a in AGES" :key="a" type="button" :class="{ on: choice.age === a }" @click="choice.age = a">{{ a }}</button>
          </div>
        </div>
        <div class="night-field">
          <span>{{ choice.kind === 'movie' ? t('At most (minutes)') : t('At most (minutes, a show: per episode)') }}</span>
          <div class="night-minutes">
            <div class="seg night-seg">
              <button type="button" :class="{ on: !maxNum }" @click="setMax(0)">{{ t('any') }}</button>
              <button v-for="m in MINUTES" :key="m" type="button" :class="{ on: maxNum === m }" @click="setMax(m)">{{ m }}</button>
            </div>
            <input v-model="choice.max" class="num" type="number" min="0" step="5" :placeholder="t('other')" :aria-label="t('At most (minutes)')">
          </div>
        </div>
        <label>{{ t('Titles in the vote') }}
          <select v-model="choice.count"><option v-for="n in [10, 20, 30, 40]" :key="n" :value="n">{{ n }}</option></select>
        </label>
        <p v-if="choices" class="dim night-pool">{{ t('{n} titles to choose from', { n: choices.count }) }}</p>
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
          <span v-for="p in night.people" :key="p.name" class="pill" :class="{ done: p.done, away: p.away }">{{ p.name }} · {{ p.away ? t('away') : `${p.voted}/${night.films.length}` }}</span>
          <button v-if="isHost && !night.matched && !inviteOpen" class="small night-invite-open" @click="inviteOpen = true">{{ t('Invite others') }}</button>
        </div>
      </div>
      <!-- The host: the way in for the others (folded away once someone joined or after the first card). -->
      <div v-if="isHost && !night.matched && inviteOpen" class="panel night-invite">
        <!-- An SVG the server made from the link. -->
        <div class="night-qr" v-html="night.qr"></div>
        <div>
          <p>{{ t('The others scan the code with their phone camera, or open the link:') }}</p>
          <p class="night-link"><a :href="night.link" target="_blank" rel="noopener">{{ night.link }}</a></p>
          <p class="dim">{{ t('Code: {code}', { code: night.code }) }}</p>
          <button class="small" @click="copy">{{ t('Copy the link') }}</button>
          <button class="small" @click="inviteOpen = false">{{ t('Fold away') }}</button>
          <button class="small" @click="end">{{ t('End') }}</button>
        </div>
      </div>

      <!-- The match. -->
      <div v-if="night.matched" class="night-center night-match">
        <h2>{{ t('It’s a match!') }}</h2>
        <img :src="night.matched.poster + '?w=400'" alt="">
        <h3>{{ night.matched.title }} <span v-if="night.matched.year" class="dim">({{ night.matched.year }})</span></h3>
        <button v-if="isHost" class="primary" @click="play(night.matched)">{{ playText(night.matched) }}</button>
        <p v-else class="dim">{{ t('Everyone likes it. Enjoy the movie!') }}</p>
        <button v-if="isHost" @click="end">{{ t('End') }}</button>
      </div>

      <!-- The card to swipe: always the same height, so that the buttons below stay where they are. -->
      <div v-else-if="next" class="night-deck">
        <div class="night-card" :style="{ transform: `translateX(${drag}px) rotate(${drag / 25}deg)` }" :class="{ yes: drag > 40, no: drag < -40 }"
          @pointerdown="down" @pointermove="move" @pointerup="up" @pointercancel="up">
          <img :src="next.poster + '?w=500'" alt="" draggable="false">
          <div class="night-info">
            <h2 :title="next.title">{{ next.title }} <span v-if="next.year" class="dim">({{ next.year }})</span></h2>
            <p class="dim night-facts">{{ facts(next) }}</p>
            <p class="night-summary">{{ next.summary }}</p>
          </div>
        </div>
        <div class="night-buttons">
          <button class="night-small" :disabled="!last" :title="t('Back (⌫)')" :aria-label="t('Back')" @click="back"><Icon name="undo" /></button>
          <button class="night-no" :title="t('Not today (←)')" :aria-label="t('Not today')" @click="vote(false)"><Icon name="thumbDown" /></button>
          <span class="dim night-count">{{ mine + 1 }} / {{ night.films.length }}</span>
          <button class="night-yes" :title="t('Yes, gladly (→)')" :aria-label="t('Yes, gladly')" @click="vote(true)"><Icon name="thumbUp" /></button>
          <button class="night-small" :title="t('Skip for now (↓)')" :aria-label="t('Skip')" @click="skip"><Icon name="next" /></button>
        </div>
        <!-- Below the buttons, so that they stay where they are when it opens. -->
        <button class="small night-more" :aria-expanded="more" @click="more = !more">{{ more ? t('Less') : t('More') }}</button>
        <div v-if="more" class="panel night-details">
          <p v-if="next.tagline" class="dim"><i>{{ next.tagline }}</i></p>
          <p class="dim">{{ facts(next) }}<template v-if="next.rating"> · ★ {{ next.rating.toFixed(1) }}</template></p>
          <p v-if="next.summary">{{ next.summary }}</p>
          <p v-if="next.directors?.length"><b>{{ next.type === 'show' ? t('Created by') : t('Directed by') }}</b> {{ next.directors.join(', ') }}</p>
          <template v-if="next.cast?.length">
            <b>{{ t('Cast') }}</b>
            <ul><li v-for="(c, i) in next.cast" :key="i">{{ c.name }}<span v-if="c.role" class="dim"> · {{ c.role }}</span></li></ul>
          </template>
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
              <button v-if="isHost" class="small primary" @click="play(f)">{{ playText(f) }}</button>
            </div>
          </div>
          <RouterLink v-if="isHost" to="/night" class="btn">{{ t('Start a new one') }}</RouterLink>
        </template>
        <template v-else>
          <h2>{{ t('You are through!') }}</h2>
          <p class="dim">{{ t('Waiting for the others…') }}</p>
        </template>
        <button v-if="last && !night.done" class="small" @click="back"><Icon name="undo" /> {{ t('Back') }}</button>
      </div>
    </template>
  </div>
</template>
