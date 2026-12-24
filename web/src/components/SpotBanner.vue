<script setup lang="ts">
// The home page's banner, as spotlight() in the classic app: a few titles in turn, big, over their
// backdrop. Each stays about nine seconds (the bar in its dot shows how long; the mouse on the banner
// holds it), a dot or a swipe picks another. Nothing turns by itself when the system asks for less motion.
import { computed, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { get, list, picture, type Item } from '../api';
import { fmtDur, fmtTime, isPlayable, resumeAt, seasonTitle } from '../format';
import { t } from '../i18n';
import { playIdFor } from '../versions';

export interface Spot { it: Item, label: string }
const props = defineProps<{ spots: Spot[] }>();
const router = useRouter();

const cur = ref(0);
// Backdrops already asked for: this one and the next, so a turn shows a loaded picture; once this one is there
// also the one before, for a swipe back.
const loaded = ref<Set<number>>(new Set());
const ready = ref<Set<number>>(new Set());
const quick = ref(false);  // the last turn was by hand (a swipe, a dot): the picture fades in faster
const calm = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
const turning = computed(() => props.spots.length > 1 && !calm);
// A new list (a scan brought new titles) starts at the first; the same keeps its place.
watch(() => props.spots.map(s => s.it.id).join(','), () => { cur.value = 0; loaded.value = new Set(); ready.value = new Set(); go(0); });

const artId = (it: Item) => it.grandparentRatingKey || (it.type === 'season' ? it.parentRatingKey : null) || it.id;
const art = (i: number) => { const it = props.spots[i].it; return picture(`/library/metadata/${artId(it)}/art?v=${it.updatedAt || 0}`); };

// The title's logo, when it has one, instead of its name. It is loaded ahead (this title and the next,
// like the backdrops) and the name only shows when there is none or it does not load, so the name does
// not flash up first and then give way to the logo. An episode or season shows its show's logo (as the
// player does); when the show has none, that request fails and the name shows.
const logoUrl = (it: Item) => {
  const show = it.type === 'episode' ? it.grandparentRatingKey : it.type === 'season' ? it.parentRatingKey : null;
  if (it.type === 'episode' || it.type === 'season') return show ? picture(`/library/metadata/${show}/logo`) : '';
  return it.clearLogo ? picture(it.clearLogo) : '';
};
const logoState = ref<Record<string, 'ok' | 'bad'>>({});
const logoAsked = new Set<string>();
function preloadLogo(it: Item) {
  const url = logoUrl(it);
  if (!url || logoAsked.has(url)) return;
  logoAsked.add(url);
  const img = new Image();
  img.onload = () => { logoState.value[url] = 'ok'; };
  img.onerror = () => { logoState.value[url] = 'bad'; };
  img.src = url;
}

function before() {
  const n = props.spots.length;
  if (n && ready.value.has(cur.value)) loaded.value = new Set([...loaded.value, (cur.value + n - 1) % n]);
}
function drawn(i: number) { ready.value = new Set([...ready.value, i]); before(); }
function go(i: number, byHand = false) {
  const n = props.spots.length;
  if (!n) return;
  i = (i + n) % n;
  cur.value = i; quick.value = byHand;
  loaded.value = new Set([...loaded.value, i, (i + 1) % n]);
  preloadLogo(props.spots[i].it);
  preloadLogo(props.spots[(i + 1) % n].it);
  before();
}
go(0);

const spot = computed(() => props.spots[cur.value]);
const title = computed(() => { const it = spot.value.it; return it.type === 'episode' ? it.grandparentTitle : it.type === 'season' ? it.parentTitle : it.title; });
const facts = computed(() => {
  const it = spot.value.it;
  const sub = it.type === 'episode' ? `${t('S{n}', { n: it.parentIndex || 0 })} ${t('E{n}', { n: it.index || 0 })} · ${it.title}` : it.type === 'season' ? seasonTitle(it.title) : '';
  const rest = [it.year, it.duration && it.type !== 'show' ? fmtDur(it.duration) : '', ...(it.genres || []).slice(0, 2)].filter(Boolean).join(' · ');
  return [sub, rest].filter(Boolean).join(' · ');
});
const at = computed(() => resumeAt(spot.value.it));
const playable = computed(() => isPlayable(spot.value.it) && !spot.value.it.missing);
const logo = computed(() => { const url = logoUrl(spot.value.it); return url && logoState.value[url] !== 'bad' ? url : ''; });
const logoReady = computed(() => logoState.value[logo.value] === 'ok');

async function play() { const it = spot.value.it, from = at.value, id = await playIdFor(it); if (id !== null) router.push({ name: 'play', params: { id }, query: { t: String(Math.floor(from)) } }); }
// A show or season: its next episode not watched yet (or the first).
async function playNext() {
  const eps = list<Item>(await get(`/library/metadata/${spot.value.it.id}/allLeaves`).catch(() => null));
  const next = eps.find(e => (e.viewOffset || 0) > 0 && !e.viewCount) || eps.find(e => !e.viewCount) || eps[0];
  const id = next ? await playIdFor(next) : null;
  if (next && id !== null) router.push({ name: 'play', params: { id }, query: { t: String(Math.floor(resumeAt(next))) } });
}

// The running bar in the dot ends → the next title.
function ran(e: AnimationEvent, k: number) { if (e.animationName === 'spot-run' && k === cur.value) go(cur.value + 1); }
let x0: number | null = null;
function down(e: PointerEvent) { if (e.pointerType === 'touch') x0 = e.clientX; }
function up(e: PointerEvent) {
  if (x0 === null) return;
  const dx = e.clientX - x0; x0 = null;
  if (Math.abs(dx) > 50 && props.spots.length > 1) go(cur.value + (dx < 0 ? 1 : -1), true);
}
</script>

<template>
  <section class="spot" :class="{ turning, quick }" aria-roledescription="carousel" @pointerdown="down" @pointerup="up" @pointercancel="x0 = null">
    <div class="spot-bg">
      <template v-for="(s, i) in spots" :key="s.it.id">
        <img v-if="loaded.has(i)" :src="art(i)" alt="" :class="{ on: i === cur, ok: ready.has(i) }" @load="drawn(i)">
      </template>
    </div>
    <div :key="cur" class="spot-body">
      <div v-if="spot.label" class="spot-label">{{ spot.label }}</div>
      <h2 class="spot-title" :class="{ 'logo-wait': logo && !logoReady }"><img v-if="logo" :src="logo" :alt="title"><template v-else>{{ title }}</template></h2>
      <div v-if="facts" class="spot-facts">{{ facts }}</div>
      <p v-if="spot.it.summary" class="spot-sum">{{ spot.it.summary }}</p>
      <div class="spot-act">
        <button v-if="playable" class="primary big" @click="play">{{ at ? t('▶ Resume from {time}', { time: fmtTime(at) }) : t('▶ Play') }}</button>
        <button v-else-if="(spot.it.type === 'show' || spot.it.type === 'season') && spot.it.leafCount" class="primary big" @click="playNext">{{ t('▶ Play next episode') }}</button>
        <RouterLink class="spot-more" :to="'/item/' + spot.it.id">{{ t('More info') }}</RouterLink>
      </div>
    </div>
    <div v-if="spots.length > 1" class="spot-dots">
      <!-- (The button is a bigger, invisible place to tap; the dot is the <i> in it.) -->
      <button v-for="(s, k) in spots" :key="s.it.id" type="button" :class="{ on: k === cur }" :aria-current="k === cur" :title="s.it.grandparentTitle || s.it.title"
        :aria-label="s.it.grandparentTitle || s.it.title" @click="go(k, true)"><i @animationend="ran($event, k)"></i></button>
    </div>
  </section>
</template>
