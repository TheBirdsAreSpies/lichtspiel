<script setup lang="ts">
// Statistics, for everyone: one's own viewing (the owner sees everyone's or picks one person) over the last
// month, year or everything: totals, per day, week or month, the times of day, the most watched shows,
// movies and genres, who watches how much; for the owner also the load on the server per hour of the day.
import { computed, onMounted, ref, watch } from 'vue';
import { get, picture, session } from '../api';
import { fmtDur, fmtNum, hour12 } from '../format';
import { lang, t } from '../i18n';
import BarChart, { type Bucket } from '../components/BarChart.vue';
import HeatChart from '../components/HeatChart.vue';
import Skeleton from '../components/Skeleton.vue';

type Kind = 'movie' | 'episode' | 'other';
interface Ranked { id: number, title?: string, year?: number, thumb?: string, plays: number, minutes: number, show?: string, season?: number, episode?: number }
interface Named { name: string, plays: number, minutes: number, movies?: number, shows?: number, titles?: Ranked[] }
interface Stats {
  from: number, size: number, minutes: number, plays: [number, number, Kind, number][], shows: Ranked[], movies: Ranked[],
  genres: { genre: string, plays: number, minutes: number }[], users: { id: number, username: string, display_name?: string, plays: number, minutes: number }[],
  prev?: [number, Kind, number][], rewatched?: Ranked[], decades?: { decade: number, plays: number, minutes: number }[], countries?: Named[], directors?: Named[],
  cast?: (Named & { key?: string, thumb?: string, photo?: string })[], marathon?: { at: number, minutes: number, plays: number, user?: string },
  progress?: { done: number, going: number, dropped: number, shows: (Ranked & { watched: number, total: number, user?: string })[] },
  library?: { movies: number, movies_seen: number, episodes: number, episodes_seen: number, shows: number, shows_done: number, never: (Ranked & { added_at: number })[] },
}
interface Person { id: number, username: string, display_name?: string }
interface Sample { at: number, cpu?: number, streams?: number, transcodes?: number }

const RANGES: [number, string][] = [[30, '30 days'], [90, '90 days'], [365, '1 year'], [3660, 'Everything']];
const KINDS: [string, string, string][] = [['movie', 'Movies', 'var(--s1)'], ['episode', 'Episodes', 'var(--s2)'], ['other', 'Other videos', 'var(--s3)']];
const METRICS: ['plays' | 'hours', string][] = [['plays', 'Viewings'], ['hours', 'Hours']];
const admin = computed(() => !!(session.me && session.me.admin));
const days = ref(Number(localStorage.getItem('vue-statsDays')) || 365);
const metric = ref<'plays' | 'hours'>(localStorage.getItem('vue-statsMetric') === 'plays' ? 'plays' : 'hours');
const user = ref('');
const people = ref<Person[]>([]);
const r = ref<Stats | null>(null);
const error = ref('');
watch(days, v => localStorage.setItem('vue-statsDays', String(v)));
watch(metric, v => localStorage.setItem('vue-statsMetric', v));

async function load() {
  try { r.value = await get<Stats>(`/api/stats/plays?days=${days.value}${admin.value && user.value ? '&user=' + user.value : ''}`); error.value = ''; }
  catch (e) { error.value = (e as Error).message; }
}
watch([days, user], load);
onMounted(() => {
  load();
  if (admin.value) {
    get<Person[] | { users: Person[] }>('/api/users').then(x => { people.value = Array.isArray(x) ? x : x.users || []; }).catch(() => {});
    loadLoad();
  }
});

const hours = computed(() => metric.value === 'hours');
const fmt = (v: number, full?: boolean) => (hours.value ? fmtNum(v, v && v < 10 ? 1 : 0) + (full ? ' h' : '') : fmtNum(Math.round(v * 100) / 100, v % 1 ? 1 : 0));
const shownName = (u: { username: string, display_name?: string }) => u.display_name || u.username || '?';
const watchedFor = (mins: number) => fmtDur(mins * 60000) || '0 min';
// The day of a time (seconds) in this browser's calendar, as days since 1970, and back to a date.
const dayNo = (at: number) => { const d = new Date(at * 1000); return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86400000; };
const dayDate = (n: number) => new Date(n * 86400000).toLocaleDateString(lang.value, { timeZone: 'UTC' });
// The longest run of days one after the other with viewing (and its last day), and the run up to today
// (or up to yesterday, while today has nothing yet).
function streaks(nums: number[]) {
  const s = [...new Set(nums)].sort((a, b) => a - b), have = new Set(s);
  let best = 0, bestEnd = 0, run = 0;
  s.forEach((d, i) => { run = i && d === s[i - 1] + 1 ? run + 1 : 1; if (run > best) { best = run; bestEnd = d; } });
  const today = dayNo(Date.now() / 1000);
  let cur = 0;
  for (let d = have.has(today) ? today : today - 1; have.has(d); d--) cur++;
  return { best, bestEnd, cur };
}
type Totals = { size: number, minutes: number, movies: number, episodes: number, days: number };
// Viewings, minutes, movies, episodes and days with viewing of a list of viewings [[at, kind, minutes]].
function viewTotals(list: [number, Kind, number][]): Totals {
  let minutes = 0, movies = 0, episodes = 0;
  const ds = new Set<number>();
  for (const [at, kind, m] of list) { minutes += m; if (kind === 'movie') movies++; else if (kind === 'episode') episodes++; ds.add(dayNo(at)); }
  return { size: list.length, minutes, movies, episodes, days: ds.size };
}
// "▲ +12 % vs. the year before", against the same length of time before.
const PREV_NAME: Record<number, string> = { 30: 'vs. the 30 days before', 90: 'vs. the 90 days before', 365: 'vs. the year before' };
const compare = computed(() => {
  const s = r.value; if (!s || !s.prev || !s.prev.length) return null;
  return { cur: viewTotals(s.plays.map(e => [e[0], e[2], e[3]])), prev: viewTotals(s.prev) };
});
function vs(k: keyof Totals) {
  const c = compare.value; if (!c || !c.prev[k]) return '';
  const p = Math.round((c.cur[k] - c.prev[k]) / c.prev[k] * 100);
  return `${p > 0 ? '▲ +' : p < 0 ? '▼ ' : '± '}${fmtNum(p, 0)} % ${t(PREV_NAME[days.value] || 'vs. the time before')}`;
}
const streak = computed(() => streaks((r.value?.plays || []).map(e => dayNo(e[0]))));
const val = (x: { plays: number, minutes: number }) => (hours.value ? x.minutes : x.plays);
const maxOf = (l?: { plays: number, minutes: number }[]) => Math.max(1e-9, ...(l || []).map(val));
const pct = (f: number) => `width:${Math.max(0, Math.min(100, f * 100)).toFixed(1)}%`;
const epName = (x: Ranked) => (x.show ? `${x.show} · ${t('S{n}', { n: x.season || 0 })} ${t('E{n}', { n: x.episode || 0 })}` : (x.year ? String(x.year) : ''));
const personTo = (p: { name: string, key?: string }) => ({ path: '/person/' + encodeURIComponent(p.key || 'byname'), query: { name: p.name || '' } });
const initials = (n: string) => (n || '?').split(' ').map(w => w[0]).slice(0, 2).join('');
const broken = ref(new Set<string>());
// The people whose movies and shows are open below them.
const opened = ref(new Set<string>());
const toggle = (k: string) => (opened.value.has(k) ? opened.value.delete(k) : opened.value.add(k));
const rewatched = computed(() => (r.value?.rewatched || []).slice().sort((a, b) => b.plays - a.plays || b.minutes - a.minutes).slice(0, 10));
const cover = computed(() => {
  const l = r.value?.library; if (!l) return [];
  return [['Movies', l.movies_seen, l.movies], ['Episodes', l.episodes_seen, l.episodes], ['Shows watched to the end', l.shows_done, l.shows]] as [string, number, number][];
});
// The viewings, and how many days around the clock the time watched is.
const watchedNote = (mins: number, n: number) => t('{n} viewings', { n: fmtNum(n, 0) }) + (mins >= 2880 ? ' · ' + t('{n} days nonstop', { n: fmtNum(Math.round(mins / 1440), 0) }) : '');
const hourName = (h: number) => new Date(2024, 0, 1, h).toLocaleTimeString(lang.value, { hour: '2-digit', minute: '2-digit', hour12: hour12() });

// Per day, per week beyond 90 days, per month beyond a year (counted in this browser's time zone).
const view = computed(() => {
  const s = r.value; if (!s) return null;
  const add = (mins: number) => (hours.value ? mins / 60 : 1);
  const first = s.plays.length ? s.plays[0][0] : s.from;
  // In days of the calendar, the first one counted whole: a first viewing at 21:00 with the clock at 20:00 is
  // still on a day of its own (in hours it was less than that day, and its day fell off the chart).
  const span = Math.max(1, dayNo(Date.now() / 1000) - dayNo(Math.max(s.from, first)) + 1);
  const unit = span > 400 ? 'month' : span > 90 ? 'week' : 'day';
  const day0 = new Date(); day0.setHours(0, 0, 0, 0);
  const start = new Date(day0); start.setDate(start.getDate() - (Math.min(span, days.value) - 1));
  if (unit === 'week') start.setDate(start.getDate() - ((start.getDay() + 6) % 7));
  if (unit === 'month') start.setDate(1);
  const buckets: (Bucket & { from: number, to: number })[] = [];
  for (const d = new Date(start); d <= day0;) {
    const from = new Date(d);
    if (unit === 'month') d.setMonth(d.getMonth() + 1); else d.setDate(d.getDate() + (unit === 'week' ? 7 : 1));
    buckets.push({
      from: from.getTime() / 1000, to: d.getTime() / 1000, parts: { movie: 0, episode: 0, other: 0 },
      label: unit === 'month' ? from.toLocaleDateString(lang.value, { month: 'short', year: '2-digit' }) : from.toLocaleDateString(lang.value, { day: 'numeric', month: 'numeric' }),
      tip: unit === 'month' ? from.toLocaleDateString(lang.value, { month: 'long', year: 'numeric' }) : unit === 'week' ? t('Week of {date}', { date: from.toLocaleDateString(lang.value) })
        : from.toLocaleDateString(lang.value, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }),
    });
  }
  // Weekday by hour, and the days with any viewing.
  const grid = Array.from({ length: 7 }, () => new Array<number>(24).fill(0));
  const byDay = new Map<string, number>();
  let movies = 0, episodes = 0;
  for (const [at, , kind, mins] of s.plays) {
    const d = new Date(at * 1000);
    const b = buckets.find(x => at >= x.from && at < x.to);
    if (b) b.parts[kind] += add(mins);
    grid[(d.getDay() + 6) % 7][d.getHours()] += add(mins);
    const key = d.toDateString();
    byDay.set(key, (byDay.get(key) || 0) + add(mins));
    if (kind === 'movie') movies++; else if (kind === 'episode') episodes++;
  }
  const best = [...byDay.entries()].sort((a, b) => b[1] - a[1])[0];
  const byHour = grid[0].map((_, h) => grid.reduce((a, row) => a + row[h], 0));
  return { unit, span, buckets, grid, movies, episodes, daysWith: byDay.size, best, peak: byHour.indexOf(Math.max(...byHour)) };
});
const ranked = computed(() => (r.value ? [['Most watched shows', r.value.shows], ['Most watched movies', r.value.movies]] as [string, Ranked[]][] : []));
const sortBy = <T extends { plays: number, minutes: number }>(l?: T[]) => (l || []).slice().sort((a, b) => (hours.value ? b.minutes - a.minutes : b.plays - a.plays));
const amount = (x: { plays: number, minutes: number }) => (hours.value ? watchedFor(x.minutes) : t('{n}×', { n: x.plays }));
// The time watched in days around the clock, when the pointer rests on it (a day or more).
const daysOf = (x: { minutes: number }) => (x.minutes >= 1440 ? t('{n} days', { n: fmtNum(x.minutes / 1440, 1) }) : undefined);
// A person: in how many movies and shows they were.
const inTitles = (x: Named) => [x.movies ? (x.movies === 1 ? t('1 movie') : t('{n} movies', { n: x.movies })) : '', x.shows ? (x.shows === 1 ? t('1 show') : t('{n} shows', { n: x.shows })) : ''].filter(Boolean).join(' · ');

// ---- the processor per hour of the day, from the hour averages of the last 30 days (owner)
const load30 = ref<Bucket[] | null>(null);
const loadError = ref('');
async function loadLoad() {
  try {
    const x = await get<{ samples?: Sample[], step?: number }>('/api/dashboard/stats?range=30d');
    const sum = Array.from({ length: 24 }, () => ({ cpu: 0, n: 0, streams: 0, transcodes: 0, k: 0 }));
    // A value stands for its whole step (two hours over 30 days): it counts for each hour of it.
    for (const s of x.samples || []) {
      if (s.streams === undefined) continue;
      for (let o = 0; o < (x.step || 3600); o += 3600) {
        const b = sum[new Date((s.at + o) * 1000).getHours()];
        b.k++; b.streams += s.streams || 0; b.transcodes += s.transcodes || 0;
        if (typeof s.cpu === 'number') { b.cpu += s.cpu; b.n++; }
      }
    }
    load30.value = sum.some(b => b.k) ? sum.map((b, h) => ({
      label: String(h), parts: { cpu: b.n ? b.cpu / b.n : 0 },
      tip: `${hourName(h)} – ${hourName((h + 1) % 24)} · ` + t('{n} streams, {c} converted on average', { n: fmtNum(b.k ? b.streams / b.k : 0, 1), c: fmtNum(b.k ? b.transcodes / b.k : 0, 1) }),
    })) : [];
  } catch (e) { loadError.value = (e as Error).message; }
}
const LOAD_KEYS: [string, string, string][] = [['cpu', 'Processor', 'var(--s3)']];
const pctFmt = (v: number, full?: boolean) => fmtNum(v, v && v < 10 ? 1 : 0) + (full ? ' %' : '');
</script>

<template>
  <div class="dash">
    <div class="dash-head">
      <h1>{{ t('Statistics') }}</h1>
      <div class="hist-tools">
        <div class="seg"><button v-for="[v, l] in RANGES" :key="v" class="small" :class="{ on: days === v }" @click="days = v">{{ t(l) }}</button></div>
        <div class="seg"><button v-for="[v, l] in METRICS" :key="v" class="small" :class="{ on: metric === v }" @click="metric = v">{{ t(l) }}</button></div>
        <select v-if="people.length" v-model="user" :aria-label="t('User')"><option value="">{{ t('Everyone') }}</option><option v-for="u in people" :key="u.id" :value="String(u.id)">{{ shownName(u) }}</option></select>
      </div>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <Skeleton v-else-if="!r || !view" kind="cards" :n="6" />
    <template v-else>
      <div class="tiles fit">
        <div class="tile wide"><div class="dim lbl">{{ t('Watched') }}</div><div class="val">{{ watchedFor(r.minutes) }}</div><div class="dim note">{{ watchedNote(r.minutes, r.size) }}</div>
          <div v-if="vs('minutes')" class="dim delta">{{ vs('minutes') }}</div></div>
        <div class="tile"><div class="dim lbl">{{ t('Movies') }}</div><div class="val">{{ fmtNum(view.movies, 0) }}</div><div v-if="vs('movies')" class="dim delta">{{ vs('movies') }}</div></div>
        <div class="tile"><div class="dim lbl">{{ t('Episodes') }}</div><div class="val">{{ fmtNum(view.episodes, 0) }}</div><div v-if="vs('episodes')" class="dim delta">{{ vs('episodes') }}</div></div>
        <div class="tile"><div class="dim lbl">{{ t('Days with viewing') }}</div><div class="val">{{ fmtNum(view.daysWith, 0) }}</div>
          <div v-if="view.best" class="dim note">{{ t('Most on {date}: {v}', { date: new Date(view.best[0]).toLocaleDateString(lang), v: fmt(view.best[1], true) }) }}</div>
          <div v-if="vs('days')" class="dim delta">{{ vs('days') }}</div></div>
        <div v-if="r.plays.length" class="tile"><div class="dim lbl">{{ t('Favourite time') }}</div><div class="val">{{ hourName(view.peak) }}</div>
          <div class="dim note">{{ t('{a} to {b}', { a: hourName(view.peak), b: hourName((view.peak + 1) % 24) }) }}</div></div>
        <div v-if="streak.best" class="tile"><div class="dim lbl">{{ t('Longest streak') }}</div><div class="val">{{ t('{n} days', { n: fmtNum(streak.best, 0) }) }}</div>
          <div class="dim note">{{ streak.cur > 1 ? t('Now {n} days in a row', { n: streak.cur }) : t('Up to {date}', { date: dayDate(streak.bestEnd) }) }}</div></div>
        <div v-if="r.size" class="tile"><div class="dim lbl">{{ t('Per day on average') }}</div><div class="val">{{ watchedFor(r.minutes / view.span) }}</div>
          <div class="dim note">{{ t('{v} per viewing', { v: watchedFor(r.minutes / r.size) }) }}</div></div>
        <div v-if="r.marathon" class="tile"><div class="dim lbl">{{ t('Longest marathon') }}</div><div class="val">{{ watchedFor(r.marathon.minutes) }}</div>
          <div class="dim note">{{ t('{n} in a row on {date}', { n: r.marathon.plays, date: new Date(r.marathon.at * 1000).toLocaleDateString(lang) }) + (admin && !user && r.marathon.user ? ' · ' + r.marathon.user : '') }}</div></div>
      </div>
      <div class="panel">
        <div class="ch-title"><b>{{ hours ? t('Hours watched per {unit}', { unit: t(view.unit) }) : t('Viewings per {unit}', { unit: t(view.unit) }) }}</b></div>
        <BarChart :buckets="view.buckets" :keys="KINDS" :fmt="fmt" />
      </div>
      <div class="panel">
        <div class="ch-title"><b>{{ t('Times of day') }}</b><span class="dim">{{ hours ? t('Hours watched') : t('Viewings') }}</span></div>
        <HeatChart :grid="view.grid" :fmt="fmt" />
      </div>
      <div class="dash-cols">
        <div v-for="[label, items] in ranked" :key="label" class="panel"><b>{{ t(label) }}</b>
          <ol v-if="items && items.length" class="ranked">
            <li v-for="x in sortBy(items)" :key="x.id">
              <img :src="picture(x.thumb, 60)" alt="" loading="lazy">
              <div class="grow"><RouterLink :to="'/item/' + x.id">{{ x.title || t('(removed)') }}</RouterLink><div class="dim">{{ x.year || '' }}</div></div>
              <span class="dim" :title="daysOf(x)">{{ amount(x) }}</span>
            </li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
      </div>
      <div class="dash-cols">
        <div class="panel"><b>{{ t('Genres') }}</b>
          <ol v-if="r.genres && r.genres.length" class="ranked">
            <li v-for="x in sortBy(r.genres)" :key="x.genre"><div class="grow">{{ x.genre }}</div><span class="dim" :title="daysOf(x)">{{ amount(x) }}</span></li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
        <div v-if="admin && !user" class="panel"><b>{{ t('Who watches how much') }}</b>
          <ol v-if="r.users && r.users.length" class="ranked">
            <li v-for="x in sortBy(r.users)" :key="x.id"><div class="grow"><b>{{ shownName(x) }}</b></div><span class="dim">{{ t('{n} viewings · {h} watched', { n: x.plays, h: watchedFor(x.minutes) }) }}</span></li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
      </div>
      <div class="dash-cols">
        <div class="panel"><b>{{ t('Actors watched most') }}</b>
          <ol v-if="r.cast && r.cast.length" class="ranked">
            <template v-for="x in sortBy(r.cast).slice(0, 10)" :key="x.name">
            <li>
              <img v-if="(x.thumb || x.photo) && !broken.has(x.name)" :src="x.thumb ? picture(x.thumb, 60) : x.photo" alt="" loading="lazy" referrerpolicy="no-referrer" @error="broken.add(x.name)">
              <div v-else class="initials">{{ initials(x.name) }}</div>
              <div class="grow"><RouterLink :to="personTo(x)">{{ x.name }}</RouterLink></div>
              <span class="dim amount" :title="daysOf(x)"><div>{{ amount(x) }}</div><button v-if="inTitles(x) && x.titles && x.titles.length" class="titles" :aria-expanded="opened.has('c' + x.name)" :title="t('Show which ones')" @click="toggle('c' + x.name)">{{ inTitles(x) }} ▾</button><div v-else-if="inTitles(x)" class="titles">{{ inTitles(x) }}</div></span>
            </li>
            <li v-if="opened.has('c' + x.name)" class="sub">
              <ol class="ranked">
                <li v-for="y in sortBy(x.titles)" :key="y.id">
                  <img :src="picture(y.thumb, 60)" alt="" loading="lazy">
                  <div class="grow"><RouterLink :to="'/item/' + y.id">{{ y.title || t('(removed)') }}</RouterLink><div class="dim">{{ y.year || '' }}</div></div>
                  <span class="dim" :title="daysOf(y)">{{ amount(y) }}</span>
                </li>
              </ol>
            </li>
            </template>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
        <div class="panel"><b>{{ t('Directors and creators') }}</b>
          <ol v-if="r.directors && r.directors.length" class="ranked">
            <template v-for="x in sortBy(r.directors).slice(0, 10)" :key="x.name">
            <li>
              <div class="grow"><RouterLink :to="personTo(x)">{{ x.name }}</RouterLink><div class="meter"><span :style="pct(val(x) / maxOf(r.directors))"></span></div></div>
              <span class="dim amount" :title="daysOf(x)"><div>{{ amount(x) }}</div><button v-if="inTitles(x) && x.titles && x.titles.length" class="titles" :aria-expanded="opened.has('d' + x.name)" :title="t('Show which ones')" @click="toggle('d' + x.name)">{{ inTitles(x) }} ▾</button><div v-else-if="inTitles(x)" class="titles">{{ inTitles(x) }}</div></span>
            </li>
            <li v-if="opened.has('d' + x.name)" class="sub">
              <ol class="ranked">
                <li v-for="y in sortBy(x.titles)" :key="y.id">
                  <img :src="picture(y.thumb, 60)" alt="" loading="lazy">
                  <div class="grow"><RouterLink :to="'/item/' + y.id">{{ y.title || t('(removed)') }}</RouterLink><div class="dim">{{ y.year || '' }}</div></div>
                  <span class="dim" :title="daysOf(y)">{{ amount(y) }}</span>
                </li>
              </ol>
            </li>
            </template>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
      </div>
      <div class="dash-cols">
        <div class="panel"><b>{{ t('Decades') }}</b>
          <ol v-if="r.decades && r.decades.length" class="ranked">
            <li v-for="x in sortBy(r.decades)" :key="x.decade">
              <div class="grow"><div>{{ t('{n}s', { n: x.decade }) }}</div><div class="meter"><span :style="pct(val(x) / maxOf(r.decades))"></span></div></div>
              <span class="dim" :title="daysOf(x)">{{ amount(x) }}</span>
            </li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
        <div class="panel"><b>{{ t('Countries') }}</b>
          <ol v-if="r.countries && r.countries.length" class="ranked">
            <li v-for="x in sortBy(r.countries).slice(0, 10)" :key="x.name">
              <div class="grow"><div>{{ x.name }}</div><div class="meter"><span :style="pct(val(x) / maxOf(r.countries))"></span></div></div>
              <span class="dim" :title="daysOf(x)">{{ amount(x) }}</span>
            </li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
      </div>
      <div class="dash-cols">
        <div class="panel"><b>{{ t('Watched more than once') }}</b>
          <ol v-if="rewatched.length" class="ranked">
            <li v-for="x in rewatched" :key="x.id">
              <img :src="picture(x.thumb, 60)" alt="" loading="lazy">
              <div class="grow"><RouterLink :to="'/item/' + x.id">{{ x.title || t('(removed)') }}</RouterLink><div class="dim">{{ epName(x) }}</div></div>
              <span class="dim">{{ t('{n}×', { n: x.plays }) }}</span>
            </li>
          </ol>
          <p v-else class="dim">{{ t('No viewings in this time.') }}</p>
        </div>
        <div v-if="r.progress" class="panel">
          <div class="ch-title"><b>{{ t('Shows') }}</b><span class="dim">{{ t('{a} finished · {b} going · {c} given up', { a: fmtNum(r.progress.done, 0), b: fmtNum(r.progress.going, 0), c: fmtNum(r.progress.dropped, 0) }) }}</span></div>
          <ol v-if="r.progress.shows.length" class="ranked">
            <li v-for="x in r.progress.shows" :key="x.id + (x.user || '')">
              <img :src="picture(x.thumb, 60)" alt="" loading="lazy">
              <div class="grow"><RouterLink :to="'/item/' + x.id">{{ x.title || t('(removed)') }}</RouterLink><div class="meter"><span :style="pct(x.watched / x.total)"></span></div></div>
              <span class="dim">{{ t('{seen}/{all} watched', { seen: x.watched, all: x.total }) + (x.user ? ' · ' + x.user : '') }}</span>
            </li>
          </ol>
          <p v-else class="dim">{{ t('No show is going at the moment.') }}</p>
        </div>
      </div>
      <div v-if="r.library" class="panel">
        <div class="ch-title"><b>{{ t('The library') }}</b><span class="dim">{{ admin && !user ? t('Ever watched by anyone') : t('Ever watched') }}</span></div>
        <div class="cover">
          <div v-for="[l, a, b] in cover" :key="l">
            <div class="dim">{{ t(l) }}</div>
            <div class="num">{{ t('{a} of {b}', { a: fmtNum(a, 0), b: fmtNum(b, 0) }) }}<span class="dim"> · {{ fmtNum(b ? a / b * 100 : 0, 0) }} %</span></div>
            <div class="meter"><span :style="pct(b ? a / b : 0)"></span></div>
          </div>
        </div>
        <template v-if="r.library.never.length">
          <div class="dim" style="margin-top: 16px">{{ t('Longest in the library and never watched') }}</div>
          <ol class="ranked">
            <li v-for="x in r.library.never" :key="x.id">
              <img :src="picture(x.thumb, 60)" alt="" loading="lazy">
              <div class="grow"><RouterLink :to="'/item/' + x.id">{{ x.title || t('(removed)') }}</RouterLink><div class="dim">{{ x.year || '' }}</div></div>
              <span class="dim">{{ t('since {date}', { date: new Date(x.added_at * 1000).toLocaleDateString(lang) }) }}</span>
            </li>
          </ol>
        </template>
      </div>
    </template>
    <div v-if="admin" class="panel">
      <div class="ch-title"><b>{{ t('Load on the server by time of day') }}</b><span class="dim">{{ t('Average of the last 30 days') }}</span></div>
      <p v-if="loadError" class="dim">{{ loadError }}</p>
      <Skeleton v-else-if="load30 === null" kind="cards" :n="6" />
      <p v-else-if="!load30.length" class="dim">{{ t('Nothing measured yet.') }}</p>
      <BarChart v-else :buckets="load30" :keys="LOAD_KEYS" :fmt="pctFmt" :height="180" />
    </div>
  </div>
</template>
