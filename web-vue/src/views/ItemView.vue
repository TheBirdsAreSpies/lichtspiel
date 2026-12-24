<script lang="ts">
// The season chosen on a show's page, by the show's id (while the app is open): back from an episode, it is the one shown.
const SEASON_PICK = new Map<string, number>();
// The same for the part of a long season, by the season's id; `next` is the part that was next to watch then
// (once another one is, the choice is over).
const PART_PICK = new Map<number, { part: number, next: number }>();
// How big the cast's pictures are (the slider above a title's page), remembered in this browser under the classic
// app's name, so both use it.
const readCastSize = () => { let v = 1; try { v = Number(localStorage.getItem('castSize') || '1') || 1; } catch { /* private window */ } return Math.min(1.6, Math.max(0.7, v)); };
document.documentElement.style.setProperty('--cast-size', String(readCastSize()));
</script>

<script setup lang="ts">
// A movie, show, season or episode: backdrop, poster, details, play / resume, watched, favorite and
// watchlist; a show's seasons with their episodes, a season's episodes, the cast and related rows.
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { api, get, getAhead, list, picture, pref, session, ticket, withTicket, type Chapter, type Hub, type Item, type Person } from '../api';
import { chapterName, fmtDur, fmtTime, isPlayable, isWatched, RELEASES, releaseName, resumeAt, seasonTitle } from '../format';
import { playAll, smartShuffle } from '../queue';
import { lang, t } from '../i18n';
import { cardsIn } from '../motion';
import EditDetails from '../components/EditDetails.vue';
import ItemMenu from '../components/ItemMenu.vue';
import ScoreBadges from '../components/ScoreBadges.vue';
import ActivityRow from '../components/ActivityRow.vue';
import { LINK_MARKS } from '../scoreMarks';
import MediaPanel from '../components/MediaPanel.vue';
import StarRating from '../components/StarRating.vue';
import Modal from '../components/Modal.vue';
import { startTheme, stopTheme } from '../theme';
import Icon from '../components/Icon.vue';
import PosterCard from '../components/PosterCard.vue';
import PosterRow from '../components/PosterRow.vue';
import PickBar from '../components/PickBar.vue';
import EpisodeNav from '../components/EpisodeNav.vue';
import TrackPicker from '../components/TrackPicker.vue';
import { pictureTint } from '../tint';
import { keepVersion, keptVersion, versionName } from '../versions';

const props = defineProps<{ id: string }>();
const router = useRouter();
const it = ref<Item | null>(null);
const kids = ref<Item[]>([]);
const season = ref<Item | null>(null);
// A show's seasons as posters instead of tabs (Settings → Account → Seasons of a show); a single one shows its episodes.
const asPosters = computed(() => it.value?.type === 'show' && kids.value.length > 1 && pref('seasonView', 'pills') === 'posters');
const episodes = ref<Item[]>([]);
const top = ref<Item | null>(null);
const related = ref<Hub[]>([]);
const chapters = ref<Chapter[]>([]);
const error = ref('');
const editing = ref(false);
// An episode card's pencil (admins): that episode's details.
const editingEp = ref(0);
// The background: the picture dimmed behind the whole page (as in Plex), the picture at the top fading into the
// page, or only its colours (as Plex when the picture is off). The button above the title steps through them,
// remembered in this browser (both web apps; '1', 'top', '0').
type ArtMode = 'page' | 'top' | 'off';
const ART_MODES: ArtMode[] = ['page', 'top', 'off'];
const ART_LABELS: Record<ArtMode, string> = { page: 'Background: whole page', top: 'Background: at the top', off: 'Background: colours only' };
const readArtMode = (): ArtMode => { try { const v = localStorage.getItem('artBg'); return v === '0' ? 'off' : v === 'top' ? 'top' : 'page'; } catch { return 'page'; } };
const artMode = ref<ArtMode>(readArtMode()), artBroken = ref(false);
function nextArtMode() {
  const m = ART_MODES[(ART_MODES.indexOf(artMode.value) + 1) % ART_MODES.length];
  artMode.value = m;
  try { localStorage.setItem('artBg', m === 'page' ? '1' : m === 'top' ? 'top' : '0'); } catch { /* private window */ }
}
const castSize = ref(readCastSize());
function setCastSize(v: string) {
  try { localStorage.setItem('castSize', v); } catch { /* private window */ }
  castSize.value = readCastSize();
  document.documentElement.style.setProperty('--cast-size', String(castSize.value));
}

async function load() {
  error.value = '';
  const id = props.id;
  try {
    const item = list<Item>(await getAhead('/library/metadata/' + id))[0];
    if (props.id !== id) return; // another page meanwhile
    if (!item) { error.value = t('Not found'); return; }
    const topId = item.grandparentRatingKey || (item.type === 'season' ? item.parentRatingKey : null);
    // (The show an episode or season belongs to, for its cast and scores, fills in when it is here: the page does not wait.)
    if (String(top.value?.id) !== String(topId)) top.value = null;
    if (topId) get('/library/metadata/' + topId).then(j => { if (props.id === id) top.value = list<Item>(j)[0] || null; }).catch(() => {});
    const k = ['show', 'season', 'artist', 'album'].includes(item.type) ? list<Item>(await getAhead(`/library/metadata/${item.id}/children`)) : [];
    if (props.id !== id) return;
    it.value = item; kids.value = k;
    startTheme(String(item.id));
    if (item.Media?.length && !item.missing) loadChapters(item.id);
    // A show opens on the season last chosen there, else on the first with something left to watch.
    // (As posters the seasons have their episodes on their own pages.)
    if (item.type === 'show' && k.length && !asPosters.value && !season.value) season.value = k.find(s => s.id === SEASON_PICK.get(String(item.id))) || k.find(s => !isWatched(s) && (s.index || 0) > 0) || k.find(s => (s.index || 0) > 0) || k[0];
    if (item.type === 'movie' || item.type === 'show') {
      get(`/library/metadata/${item.id}/related?count=20`).then(j => { related.value = list<Hub>(j, 'Hub'); }).catch(() => {});
    }
  } catch (e) { if (props.id === id) error.value = (e as Error).message; }
}
// The chapters, with a still each: part of the video, so the title's own ticket opens them (not the pictures').
async function loadChapters(id: number) {
  try {
    const all = list<Chapter>(await get(`/library/metadata/${id}/chapters`), 'Chapter');
    const tk = all.length ? await ticket('item=' + id) : '';
    if (it.value?.id === id) chapters.value = all.map(c => ({ ...c, thumb: c.thumb && withTicket(c.thumb, tk) }));
  } catch { /* none */ }
}
// After a change (watched, edited, a season deleted): the page again, with the chosen season's episodes.
async function reload() {
  seasonEps.clear();
  await load();
  const s = season.value;
  if (s) season.value = kids.value.find(k => k.id === s.id) || kids.value[0] || null;
}
watch(() => props.id, () => { season.value = null; related.value = []; chapters.value = []; artBroken.value = false; load(); }, { immediate: true });
onBeforeUnmount(stopTheme);
// The plot, folded to six lines; "More" under it opens it (only there when it is longer than that).
const plotEl = ref<HTMLElement | null>(null);
const plotOpen = ref(false), plotLong = ref(false);
function measurePlot() { const p = plotEl.value; if (p && !plotOpen.value) plotLong.value = p.scrollHeight > p.clientHeight + 1; }
const plotSized = new ResizeObserver(measurePlot);
watch(plotEl, (p, old) => { if (old) plotSized.unobserve(old); if (p) plotSized.observe(p); });
watch(() => it.value?.summary, async () => { plotOpen.value = false; await nextTick(); measurePlot(); });
onBeforeUnmount(() => plotSized.disconnect());
// Another season: its episodes take the place of the shown ones once they are there (the old ones stay,
// dimmed, meanwhile, so nothing jumps); seasons seen once on this page come at once.
const seasonEps = new Map<number, Item[]>();
const epsLoading = ref(false);
const epsShown = ref(0); // which season the list shows (its key: a new list comes in card by card)
const epsBox = ref<HTMLElement | null>(null);
watch(() => props.id, () => seasonEps.clear());
watch(season, async (s, was) => {
  if (!s) { episodes.value = []; return; }
  let eps = seasonEps.get(s.id);
  if (!eps) {
    epsLoading.value = true;
    eps = list<Item>(await get(`/library/metadata/${s.id}/children`).catch(() => null));
    if (season.value !== s) return; // another season was chosen meanwhile
    seasonEps.set(s.id, eps);
  }
  epsLoading.value = false;
  episodes.value = eps;
  epsShown.value = s.id;
  if (was && was.id === s.id) return;
  await nextTick();
  if (epsBox.value) cardsIn(epsBox.value, !was);
});
// A long season (more than 40 episodes) in parts, so nobody scrolls past a hundred cards, for who wants it
// (Settings → Account → Split long seasons): pills with the
// episodes' numbers (1–25, 26–50 …); it opens on the part with the next episode to watch.
const LONG = 40;
const listed = computed<Item[]>(() => (it.value?.type === 'show' ? episodes.value : it.value?.type === 'season' ? kids.value : []));
const listedId = computed(() => (it.value?.type === 'show' ? epsShown.value : it.value?.id || 0));
const parts = computed(() => {
  const eps = listed.value;
  if (eps.length <= LONG || pref('splitSeasons', '0') !== '1') return [];
  const size = eps.length > 200 ? 50 : 25;
  const numbered = eps.every((e, i) => !!e.index && (!i || e.index >= (eps[i - 1].index || 0)));
  const out: { eps: Item[], name: string, left: number }[] = [];
  for (let i = 0; i < eps.length;) {
    const end = eps.length - i - size <= 5 ? eps.length : i + size; // (a few left over stay with the last part)
    const of = eps.slice(i, end), a = numbered ? of[0].index : i + 1, b = numbered ? of[of.length - 1].index : end;
    out.push({ eps: of, name: a === b ? String(a) : `${a}–${b}`, left: of.filter(e => !e.viewCount).length });
    i = end;
  }
  return out;
});
// The part with the episode "Play next episode" would play.
const nextPart = () => {
  const eps = listed.value, e = eps.find(x => (x.viewOffset || 0) > 0 && !x.viewCount) || eps.find(x => !x.viewCount);
  return e ? Math.max(0, parts.value.findIndex(p => p.eps.includes(e))) : 0;
};
const partPicked = ref(0);
const part = computed(() => Math.min(partPicked.value, Math.max(0, parts.value.length - 1)));
const shownEps = computed(() => (parts.value.length ? parts.value[part.value].eps : listed.value));
// Several episodes picked, as posters in a library are: the circle (or Ctrl-click), Shift-click for those in
// between, on a touch screen a tap while some are picked; the bar at the bottom acts on them. Another season
// or part starts afresh.
const epPicked = ref(new Set<number>());
let lastEpPick = -1;
function pickEp(i: number, e: { shiftKey: boolean }) {
  const all = shownEps.value, s = new Set(epPicked.value), id = all[i].id;
  if (e.shiftKey && lastEpPick >= 0) { for (let k = Math.min(lastEpPick, i); k <= Math.max(lastEpPick, i); k++) s.add(all[k].id); }
  else if (s.has(id)) s.delete(id); else s.add(id);
  lastEpPick = i; epPicked.value = s;
}
const pickedEps = computed(() => shownEps.value.filter(e => epPicked.value.has(e.id)));
function clearEpPicks() { epPicked.value = new Set(); lastEpPick = -1; }
const pickAllEps = () => { epPicked.value = new Set(shownEps.value.map(e => e.id)); };
watch([() => props.id, listedId, part], clearEpPicks);
// A click that picks instead of playing or opening: Ctrl or Shift, or a tap while some are picked on a touch screen.
const picksEp = (e: MouseEvent) => e.ctrlKey || e.metaKey || e.shiftKey || (pickedEps.value.length > 0 && matchMedia('(hover: none)').matches);
function epClick(e: MouseEvent, ep: Item, i: number) {
  if (picksEp(e)) { pickEp(i, e); return; }
  // The picture opens the episode's page; only the play button plays.
  router.push('/item/' + ep.id);
}
function epTitleClick(e: MouseEvent, i: number) { if (picksEp(e)) { e.preventDefault(); e.stopPropagation(); pickEp(i, e); } }
const epKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && pickedEps.value.length && !document.querySelector('.modal')) clearEpPicks(); };
window.addEventListener('keydown', epKey);
onBeforeUnmount(() => window.removeEventListener('keydown', epKey));
const partBox = ref<HTMLElement | null>(null);
// Only when another list is shown, not when something in it changes: the part stays while one is on it.
watch(() => (listed.value.length ? listedId.value : 0), async id => {
  if (!id || !parts.value.length) { partPicked.value = 0; return; }
  const next = nextPart(), was = PART_PICK.get(id);
  partPicked.value = was && was.next === next ? was.part : next;
  await nextTick();
  showPill();
});
// On a phone the pills are one row to swipe: the chosen one is moved into it.
function showPill() {
  const box = partBox.value, on = box?.querySelector<HTMLElement>('.on');
  if (box && on) box.scrollLeft = on.offsetLeft - box.offsetLeft - (box.clientWidth - on.offsetWidth) / 2;
}
async function pickPart(i: number, scroll = false) {
  if (i === part.value) return;
  partPicked.value = i;
  PART_PICK.set(listedId.value, { part: i, next: nextPart() });
  await nextTick();
  showPill();
  if (scroll) partBox.value?.scrollIntoView({ block: 'start', behavior: 'instant' });
  if (epsBox.value) cardsIn(epsBox.value);
}
// A season's tab: how many episodes it has; begun, how many of them are seen; all seen, a tick.
const begun = (s: Item) => (s.viewedLeafCount || 0) > 0 && !isWatched(s);
const seasonCount = (s: Item) => (!s.leafCount ? '' : begun(s) ? `${s.viewedLeafCount}/${s.leafCount}` : isWatched(s) ? `✓ ${s.leafCount}` : String(s.leafCount));
// Watched or not changed: the seasons are asked again.
watch(kids, () => seasonEps.clear());

// A season's menu (watched, edit …): the "⋯" of the chosen tab (by keyboard the chosen tab again), a right click on
// a tab or a held finger.
const tabMenu = ref<InstanceType<typeof ItemMenu> | null>(null);
const menuId = ref(0);
const menuSeason = computed(() => kids.value.find(k => k.id === menuId.value) || kids.value[0]);
function openTabMenu(s: Item, el: HTMLElement, toggle = false) { menuId.value = s.id; tabMenu.value?.openAt(el, toggle); }
let holdTimer = 0, holdX = 0, holdY = 0, touching = false, held = false;
function tabDown(e: PointerEvent, s: Item) {
  tabUp(); held = false;
  if (e.pointerType !== 'touch') return;
  const el = e.currentTarget as HTMLElement;
  holdX = e.clientX; holdY = e.clientY; touching = true;
  holdTimer = window.setTimeout(() => { held = true; navigator.vibrate?.(10); openTabMenu(s, el); }, 500);
}
function tabMove(e: PointerEvent) { if (Math.abs(e.clientX - holdX) > 10 || Math.abs(e.clientY - holdY) > 10) tabUp(); }
function tabUp() { clearTimeout(holdTimer); touching = false; }
onBeforeUnmount(tabUp);
function tabContext(e: Event, s: Item) {
  if (held) return; // the held finger opened it already
  if (touching) { tabUp(); held = true; }
  openTabMenu(s, e.currentTarget as HTMLElement);
}
function tabClick(e: Event, s: Item) {
  if (held) { held = false; e.stopPropagation(); return; } // the finger let go: the menu stays
  // The chosen tab again: its menu at its "⋯", else its season's poster. (A click by keyboard has no place: detail 0.)
  const byKey = (e as MouseEvent).detail === 0 && posterSeason.value?.id === s.id;
  if (season.value && season.value.id === s.id) { if (byKey || (e.target as HTMLElement).closest('.more')) openTabMenu(s, e.currentTarget as HTMLElement, true); else posterSeason.value = s; } else { SEASON_PICK.set(props.id, s.id); season.value = s; posterSeason.value = s; }
}
// On a show's page the poster shows the season whose tab was chosen (a click opens that season's page, "×" brings
// the show's poster back).
const posterSeason = ref<Item | null>(null);
watch(() => props.id, () => { posterSeason.value = null; });
const posterThumb = computed(() => (posterSeason.value && posterSeason.value.thumb) || it.value?.thumb || '');
function posterClick() {
  const i = it.value; if (!i) return;
  if (posterSeason.value) router.push('/item/' + posterSeason.value.id); else if (isPlayable(i)) play(i, resumeAt(i));
}
// A show: under the poster the episode up next ("Current — S1 · E3"), the first one not watched (or started) in
// the first season not watched yet; nothing once all are watched.
const upNext = ref<Item | null>(null);
watch(kids, async k => {
  upNext.value = null;
  const i = it.value, s = i && i.type === 'show' ? k.find(x => (x.index || 0) > 0 && !isWatched(x)) : null;
  if (!s) return;
  const eps = seasonEps.get(s.id) || list<Item>(await get(`/library/metadata/${s.id}/children`).catch(() => null));
  if (kids.value !== k) return; // another page (or the same again) meanwhile
  upNext.value = eps.find(e => (e.viewOffset || 0) > 0 && !e.viewCount) || eps.find(e => !e.viewCount) || null;
});
const upNextText = computed(() => {
  const e = upNext.value;
  return e ? t('Current — {episode}', { episode: `${t('S{n}', { n: e.parentIndex || 0 })} · ${t('E{n}', { n: e.index || 0 })}` }) : '';
});

const x = computed(() => (it.value && it.value.extra) || {});
// (What the page's item has besides the Item type: scores, links, trailers, the state of the match.)
type Any = Record<string, any>; // eslint-disable-line @typescript-eslint/no-explicit-any
const xa = computed<Any>(() => x.value as Any);
const topX = computed<Any>(() => ((top.value && top.value.extra) || {}) as Any);
const ratings = computed(() => xa.value.ratings || (it.value && it.value.type === 'season' ? topX.value.ratings : null));
const matchable = computed(() => !!it.value && (it.value.type === 'movie' || it.value.type === 'show'));
// Without a plot, the owner learns why: no match yet, none found, or removed by hand.
const unmatchedNote = computed(() => {
  if (!it.value || it.value.summary || !session.me?.admin || !matchable.value || xa.value.metadata_source) return '';
  return xa.value.unmatched_by_hand ? t('The match was removed — use "Match" to pick one, or "Refresh metadata" to look again.')
    : xa.value.metadata_status === 'unmatched' ? t('No details were found online for this title — use "Match" to pick the right one.') : t('Details are being looked up online…');
});
// The title on other sites. A site whose score above already links to it is left out (IMDb, TMDB); Rotten
// Tomatoes without its score (its page is known only with the score) gets a search for the title.
const links = computed(() => {
  const i = it.value; if (!i) return [] as [string, string][];
  const ids: Any = xa.value.ids || topX.value.ids || {};
  const r: Any = ratings.value || {};
  const linked = (k: string) => !!r[k]?.url;
  const title = (top.value && top.value.title) || i.title;
  return ([ids.imdb && !linked('imdb') ? ['IMDb', 'https://www.imdb.com/title/' + ids.imdb] : null,
    ids.tmdb && !linked('tmdb') ? ['TMDB', 'https://www.themoviedb.org/' + (i.type === 'movie' ? 'movie' : 'tv') + '/' + ids.tmdb] : null,
    (i.type === 'movie' || i.type === 'show' || top.value?.type === 'show') && title && !linked('rotten_tomatoes') && !linked('rotten_tomatoes_audience')
      ? ['Rotten Tomatoes', 'https://www.rottentomatoes.com/search?search=' + encodeURIComponent(title)] : null,
    i.type === 'movie' && (ids.tmdb || ids.imdb) ? ['Letterboxd', ids.tmdb ? 'https://letterboxd.com/tmdb/' + ids.tmdb : 'https://letterboxd.com/imdb/' + ids.imdb] : null,
    ids.tvmaze ? ['TVmaze', 'https://www.tvmaze.com/shows/' + ids.tvmaze] : null, ids.anilist ? ['AniList', 'https://anilist.co/anime/' + ids.anilist] : null,
    ids.mal ? ['MyAnimeList', 'https://myanimelist.net/anime/' + ids.mal] : null, ids.wikipedia ? ['Wikipedia', ids.wikipedia] : null,
    ids.wikidata ? ['Wikidata', 'https://www.wikidata.org/wiki/' + ids.wikidata] : null].filter(Boolean)) as [string, string][];
});
// A trailer file next to the movie first, else the first online trailer (played from YouTube in a box).
interface Online { key: string, name?: string, site?: string, type?: string }
type Extra = Item & { extraType?: string };
const extras = computed<Extra[]>(() => (it.value as Any | null)?.Extras || []);
const onlineVideos = computed<Online[]>(() => (matchable.value ? ((xa.value.trailers || []) as Online[]).filter(v => v && v.key) : []));
const localTrailer = computed(() => extras.value.find(e => e.extraType === 'trailer'));
const onlineTrailer = computed<Online | null>(() => onlineVideos.value[0] || null);
const watchingOnline = ref<Online | null>(null);
function playOnline(v: Online) { stopTheme(); watchingOnline.value = v; }
function playTrailer() {
  if (localTrailer.value) play(localTrailer.value, 0); else if (onlineTrailer.value) playOnline(onlineTrailer.value);
}
// The kinds of extras as the scanner names them, and of online videos as TMDB does.
const EXTRA_TYPES: Record<string, string> = { trailer: 'Trailer', behindthescenes: 'Behind the scenes', deleted: 'Deleted scene', featurette: 'Featurette', interview: 'Interview', scene: 'Scene', short: 'Short', other: 'Extra' };
const ONLINE_TYPES: Record<string, string> = { Trailer: 'Trailer', Teaser: 'Teaser', Clip: 'Scene', Featurette: 'Featurette', 'Behind the Scenes': 'Behind the scenes' };
const released = computed(() => (xa.value.originally_available ? new Date(xa.value.originally_available).toLocaleDateString(lang.value) : ''));
const cast = computed<Person[]>(() => x.value.cast || (it.value && it.value.type !== 'movie' && top.value && top.value.extra ? top.value.extra.cast || [] : []));
const art = computed(() => (it.value ? picture(`/library/metadata/${it.value.type === 'episode' ? it.value.grandparentRatingKey : it.value.id}/art?v=${it.value.updatedAt || 0}`) : ''));
// The picture that has loaded: it fades in. Kept in the state, not as a class set by hand, which Vue would drop
// the next time it sets the classes (switching the background mode left the page black).
const artIn = ref('');
// The page's colours with the picture off: from the background picture, else the poster.
const tint = ref('');
watch([() => artMode.value === 'off' && it.value, artBroken], async ([on]) => {
  if (!on || !it.value) return;
  const i = it.value, src = !artBroken.value ? picture(`/library/metadata/${i.type === 'episode' ? i.grandparentRatingKey : i.id}/art?v=${i.updatedAt || 0}`, 320) : i.thumb ? picture(i.thumb, 320) : '';
  const css = src ? await pictureTint(src) : '';
  if (it.value === i) tint.value = css;
}, { immediate: true });
watch(() => props.id, () => { tint.value = ''; });
const heading = computed(() => {
  const i = it.value; if (!i) return '';
  return i.type === 'episode' ? (i.index != null ? `${i.index}. ${i.title}` : i.title) : i.type === 'season' ? seasonTitle(i.title) : i.title;
});
// The title's logo (movie or show), when it has one, instead of its name, like the classic page; the name when it does not load.
const logoBroken = ref(false);
const logo = computed(() => (it.value && it.value.clearLogo && it.value.type !== 'episode' && it.value.type !== 'season' && !logoBroken.value ? picture(it.value.clearLogo) : ''));
watch(() => it.value && it.value.id, () => { logoBroken.value = false; });
const facts = computed(() => {
  const i = it.value; if (!i) return '';
  return [i.year, i.editionTitle, i.type === 'episode' ? t('Season {n}', { n: i.parentIndex || 0 }) : null, fmtDur(i.duration),
    i.sharedFile ? t('Episodes {a}–{b} in one file', { a: i.sharedFile.first, b: i.sharedFile.last }) : null,
    i.rating && !Object.keys(ratings.value || {}).length ? `★ ${i.rating.toLocaleString(lang.value)}` : null,
    i.leafCount ? t('{seen}/{all} watched', { seen: i.viewedLeafCount || 0, all: i.leafCount }) : null,
    i.missingLeafCount ? t('{n} unavailable', { n: i.missingLeafCount }) : null].filter(Boolean).join(' · ');
});
const crew = computed(() => ([[t('Directed by'), x.value.directors], [t('Written by'), x.value.writers], [t('Created by'), x.value.creators]] as [string, string[] | undefined][])
  .filter(r => r[1] && r[1].length) as [string, string[]][]);

// Merged by hand (the owner's "Merge"): several files of the same title. Which one plays is chosen
// here and kept per title in this browser (as in the classic app, under the same key).
const versions = computed(() => (it.value && it.value.Media && it.value.Media.length > 1 ? it.value.Media : null));
const version = ref(0);
watch(() => props.id, id => { version.value = keptVersion(id) ?? 0; }, { immediate: true });
function setVersion(v: number) { version.value = v; keepVersion(props.id, v); }
// The id that plays for this title: the chosen version's (each version is an item of its own).
// The file shown under the buttons: the chosen version's.
const shownMedia = computed(() => { const l = it.value?.Media || []; return l[Math.min(version.value, l.length - 1)] || null; });
const playId = (item: Item) => {
  const v = versions.value;
  return item === it.value && v && version.value > 0 && version.value < v.length && v[version.value].id ? v[version.value].id! : item.id;
};
function play(item: Item, at: number) {
  router.push({ name: 'play', params: { id: playId(item) }, query: { t: String(Math.floor(at)) } });
}
// After a long break: the last minutes of the episode before (up to its credits), then this one
// from where it stopped. The player plays the one before without saving anything about it.
function catchUp(item: Item) {
  const c = item.catchUp; if (!c) return;
  router.push({ name: 'play', params: { id: c.id }, query: { t: String(Math.floor(c.from / 1000)), until: String(Math.floor(c.to / 1000)), then: String(playId(item)), at: String(Math.floor(resumeAt(item))) } });
}
// A show or season: the next episode not watched yet (or the first).
async function playNext() {
  const i = it.value; if (!i) return;
  const all = list<Item>(await get(`/library/metadata/${i.id}/allLeaves`).catch(() => null));
  const eps = all.length ? all : episodes.value;
  const next = eps.find(e => (e.viewOffset || 0) > 0 && !e.viewCount) || eps.find(e => !e.viewCount) || eps[0];
  if (next) play(next, resumeAt(next));
}
async function toggleWatched() {
  const i = it.value; if (!i) return;
  await api('POST', `/:/${isWatched(i) ? 'unscrobble' : 'scrobble'}?key=${i.id}`);
  await reload();
}
async function toggleFavorite() {
  const i = it.value; if (!i) return;
  await api('PUT', `/api/items/${i.id}/favorite`, { favorite: !i.favorite });
  i.favorite = !i.favorite;
}
async function toggleWatchlist() {
  const i = it.value; if (!i) return;
  await api('PUT', `/api/items/${i.id}/watchlist`, { watchlist: !i.watchlist });
  i.watchlist = !i.watchlist;
}
// An artist or album: all its songs, one after the other (shuffled: not the same artist twice in a row).
async function playMusic(shuffle: boolean) {
  const i = it.value; if (!i) return;
  const songs = list<Item>(await get(`/library/metadata/${i.id}/allLeaves`).catch(() => null));
  if (songs.length) playAll(router, shuffle ? smartShuffle(songs) : songs);
}
const isMusicGroup = computed(() => !!it.value && (it.value.type === 'artist' || it.value.type === 'album'));
// An artist's albums by their kind (albums, EPs, singles …); an album's songs, each playing on with the rest.
const releases = computed(() => (it.value && it.value.type === 'artist' ? RELEASES.map(r => [r, kids.value.filter(k => (k.releaseType || 'album') === r)] as [string, Item[]]).filter(([, of]) => of.length) : []));
const playSong = (i: number) => playAll(router, kids.value.slice(i));
// The collections it is in, each a link to its library filtered to it.
const collections = computed(() => (x.value.collections || []).filter(Boolean));
const initials = (n?: string) => (n || '?').split(' ').map(w => w[0]).slice(0, 2).join('');
</script>

<template>
  <div class="item-page">
    <p v-if="error" class="err">{{ error }}</p>
    <div v-else-if="!it" class="detail"><div class="poster skel"></div><div class="info"><div class="skel line"></div><div class="skel line short"></div></div></div>
    <template v-else>
      <div v-if="artMode === 'off' && tint" class="page-tint" :style="{ background: tint }"></div>
      <img v-if="!artBroken" v-show="artMode !== 'off'" :src="art" alt="" class="hero" :class="{ top: artMode === 'top', in: artIn === art }" @load="artIn = art" @error="artBroken = true">
      <div class="crumbs dim">
        <span class="ep-nav">
          <button type="button" class="ep-btn" :title="t(ART_LABELS[artMode])" :aria-label="t(ART_LABELS[artMode])" :aria-pressed="artMode !== 'off'" @click="nextArtMode"><Icon name="photo" /></button>
          <input v-if="cast.length" type="range" class="cast-size" min="0.7" max="1.6" step="0.05" :value="castSize" :title="t('Size of the cast')" :aria-label="t('Size of the cast')" @input="setCastSize(($event.target as HTMLInputElement).value)">
          <template v-if="it.type === 'episode'"><span class="ep-sep" aria-hidden="true"></span><EpisodeNav :it="it" /></template>
        </span>
        <template v-if="it.grandparentTitle"><RouterLink :to="'/item/' + it.grandparentRatingKey">{{ it.grandparentTitle }}</RouterLink> › </template>
        <RouterLink v-if="it.parentTitle && it.parentRatingKey" :to="'/item/' + it.parentRatingKey">{{ seasonTitle(it.parentTitle) }}</RouterLink>
      </div>
      <div class="detail">
        <div class="poster-col">
          <div class="poster" :class="{ playable: isPlayable(it) && !posterSeason, opens: !!posterSeason }" :title="posterSeason ? t('Open season') : undefined" @click="posterClick">
            <img v-if="posterThumb" :key="posterThumb" :src="picture(posterThumb, 600)" alt="">
            <button v-if="posterSeason" class="poster-back" :title="t('The show’s poster')" :aria-label="t('The show’s poster')" @click.stop="posterSeason = null"></button>
            <button v-else-if="isPlayable(it)" class="play" :aria-label="t('Play')"><Icon name="play" /></button>
          </div>
          <RouterLink v-if="upNext" class="poster-cap" :to="'/item/' + upNext.id" :title="upNext.title">{{ upNextText }}</RouterLink>
          <div v-else-if="isWatched(it)" class="poster-cap seen-cap"><Icon name="check" /> {{ t('Watched') }}</div>
        </div>
        <div class="info">
          <h1 v-if="logo" class="logo-title"><img class="title-logo" :src="logo" :alt="heading" :title="heading" @error="logoBroken = true"></h1>
          <h1 v-else>{{ heading }}</h1>
          <div class="dim"><span v-if="it.contentRating" class="age-rating" :title="t('Age rating')">{{ it.contentRating }}</span>{{ facts }}</div>
          <!-- The review sites' scores and your own stars, side by side. -->
          <div class="rate-row">
            <ScoreBadges :ratings="ratings" />
            <StarRating :id="it.id" :key="it.id" :rating="(it as Any).userRating" />
          </div>
          <ActivityRow v-if="['movie', 'show', 'season', 'episode'].includes(it.type)" :id="it.id" />
          <p v-if="it.tagline" class="tagline">{{ it.tagline }}</p>
          <template v-if="it.summary">
            <p ref="plotEl" class="plot" :class="{ folded: !plotOpen }">{{ it.summary }}</p>
            <button v-if="plotLong || plotOpen" type="button" class="plot-more" :aria-expanded="plotOpen" @click="plotOpen = !plotOpen"><span>{{ plotOpen ? t('Less') : t('More') }}</span><Icon name="down" /></button>
          </template>
          <p v-else-if="unmatchedNote" class="dim">{{ unmatchedNote }}</p>
          <div v-if="it.genres && it.genres.length"><span v-for="g in it.genres" :key="g" class="tag">{{ g }}</span></div>
          <div v-if="crew.length || it.studio || collections.length || released || (xa.original_title && xa.original_title !== it.title)" class="kv">
            <template v-for="[k, v] in crew" :key="k"><div class="dim">{{ k }}</div><div>{{ v.join(', ') }}</div></template>
            <template v-if="it.studio"><div class="dim">{{ it.type === 'show' ? t('Network') : t('Studio') }}</div><div>{{ it.studio }}</div></template>
            <template v-if="xa.original_title && xa.original_title !== it.title"><div class="dim">{{ t('Original title') }}</div><div>{{ xa.original_title }}</div></template>
            <template v-if="released"><div class="dim">{{ it.type === 'movie' ? t('Released') : t('First aired') }}</div><div>{{ released }}</div></template>
            <template v-if="collections.length && it.librarySectionID">
              <div class="dim">{{ t('Collections') }}</div>
              <div><template v-for="(c, i) in collections" :key="c"><template v-if="i">, </template><RouterLink :to="{ path: '/library/' + it.librarySectionID, query: { collection: c } }" class="link">{{ c }}</RouterLink></template></div>
            </template>
          </div>
          <div v-if="links.length" class="dim links">{{ t('More: ') }}<template v-for="([n, u], i) in links" :key="n"><template v-if="i"> · </template><a :href="u" target="_blank" rel="noopener"><!-- (fixed SVG from scoreMarks.ts) --><span v-if="LINK_MARKS[n]" class="link-mark" v-html="LINK_MARKS[n]"></span>{{ n }}</a></template></div>
          <div class="actions">
            <button v-if="isPlayable(it) && it.missing" class="big" disabled>{{ t('Unavailable') }}</button>
            <template v-else-if="isPlayable(it)">
              <button v-if="resumeAt(it)" class="primary big" @click="play(it, resumeAt(it))">{{ t('▶ Resume from {time}', { time: fmtTime(resumeAt(it)) }) }}</button>
              <button v-if="resumeAt(it)" class="iconbtn round" :title="t('▶ Play from start')" @click="play(it, 0)"><Icon name="restart" /></button>
              <button v-else class="primary big" @click="play(it, 0)">{{ t('▶ Play') }}</button>
              <button v-if="it.catchUp" class="big" :title="t('The last minutes of S{s}E{e} before its credits, then this episode', { s: it.catchUp.parentIndex || 0, e: it.catchUp.index || 0 })"
                @click="catchUp(it)">{{ t('What happened so far') }}</button>
              <select v-if="versions" :value="Math.min(version, versions.length - 1)" :title="t('Version')" :aria-label="t('Version')" @change="setVersion(Number(($event.target as HTMLSelectElement).value))">
                <option v-for="(m, i) in versions" :key="i" :value="i">{{ versionName(m) }}</option>
              </select>
            </template>
            <template v-else-if="it.leafCount && isMusicGroup">
              <button class="primary big" @click="playMusic(false)">{{ t('▶ Play') }}</button>
              <button class="big" :title="t('Random order; the same show or artist does not come twice in a row while others are left')" @click="playMusic(true)">{{ t('Shuffle') }}</button>
            </template>
            <button v-else-if="it.leafCount" class="primary big" @click="playNext">{{ t('▶ Play next episode') }}</button>
            <button v-if="localTrailer || onlineTrailer" class="big" @click="playTrailer">{{ t('▶ Trailer') }}</button>
            <button class="iconbtn round" :class="{ on: isWatched(it) }" :title="isWatched(it) ? t('Mark as unwatched') : t('Mark as watched')" @click="toggleWatched"><Icon name="check" /></button>
            <button class="iconbtn round" :class="{ on: it.favorite }" :title="it.favorite ? t('Remove from favorites') : t('Add to favorites')" @click="toggleFavorite"><Icon :name="it.favorite ? 'heart' : 'heartOff'" /></button>
            <button class="iconbtn round" :class="{ on: it.watchlist }" :title="it.watchlist ? t('Remove from watchlist') : t('Add to watchlist')" @click="toggleWatchlist"><Icon :name="it.watchlist ? 'mark' : 'markOff'" /></button>
            <button v-if="session.me?.admin && it.type !== 'clip'" class="iconbtn round" :title="t('Edit details')" :aria-label="t('Edit details')" @click="editing = true"><Icon name="edit" /></button>
            <ItemMenu v-if="it.type !== 'clip'" :item="it" @changed="reload" />
          </div>
          <TrackPicker v-if="isPlayable(it) && !it.missing && it.type !== 'track'" :key="'tp' + it.id" :it="it" />
          <MediaPanel v-if="shownMedia && !it.missing" :item="it" :media="shownMedia" :play-id="playId(it)" />
        </div>
      </div>

      <template v-if="it.type === 'show' && kids.length">
        <!-- Several seasons: tabs as pills, the one shown filled; only one: the heading says whose episodes these are. -->
        <h2 v-if="kids.length > 1" class="gap-top">{{ t('Seasons') }}</h2>
        <h2 v-else class="gap-top">{{ t('Episodes') }} <span class="dim normal">· {{ seasonTitle(kids[0].title) }}</span></h2>
        <div v-if="asPosters" class="grid season-grid">
          <PosterCard v-for="s in kids" :key="s.id" :item="s" :note="seasonCount(s)" @changed="reload" @removed="reload" />
        </div>
        <div v-else-if="kids.length > 1" class="stabs" role="tablist">
          <button v-for="s in kids" :key="s.id" type="button" role="tab" :aria-selected="!!season && season.id === s.id" :class="{ on: season && season.id === s.id }" aria-haspopup="menu"
            @click="tabClick($event, s)" @contextmenu.prevent="tabContext($event, s)" @pointerdown="tabDown($event, s)" @pointermove="tabMove" @pointerup="tabUp" @pointercancel="tabUp" @pointerleave="tabUp">
            {{ seasonTitle(s.title) }}<small v-if="s.leafCount" :class="{ quiet: !begun(s) }" :title="t('{seen}/{all} watched', { seen: s.viewedLeafCount || 0, all: s.leafCount })">{{ seasonCount(s) }}</small><small v-if="s.missingLeafCount" class="stab-gone" :title="t('{n} unavailable', { n: s.missingLeafCount })"><Icon name="trash" />{{ s.missingLeafCount }}</small>
            <span v-if="season && season.id === s.id" class="more" :title="t('More')" aria-hidden="true">⋯</span>
          </button>
        </div>
        <ItemMenu v-if="kids.length > 1 && !asPosters" ref="tabMenu" :item="menuSeason" bare @changed="reload" @removed="reload" />
      </template>
      <h2 v-else-if="it.type === 'season' && kids.length" class="gap-top">{{ t('Episodes') }}</h2>
      <!-- The episodes as cards: the still (a click plays), the name, "Episode 1 · 24 min", the plot. -->
      <div v-if="parts.length" ref="partBox" class="stabs parts" role="tablist" :aria-label="t('Episodes')">
        <button v-for="(p, i) in parts" :key="i" type="button" role="tab" :aria-selected="i === part" :class="{ on: i === part }" :title="p.left ? undefined : t('Watched')" @click="pickPart(i)">
          {{ p.name }}<small v-if="p.left && p.left < p.eps.length" :title="t('{n} not seen', { n: p.left })">{{ p.left }}</small><Icon v-else-if="!p.left" name="check" />
        </button>
      </div>
      <div v-if="listed.length" :key="listedId + '-' + part" ref="epsBox" class="eps" :class="{ loading: epsLoading, picking: pickedEps.length > 0 }">
        <div v-for="(e, i) in shownEps" :key="e.id" class="card ep-card" :class="{ watched: !!e.viewCount, missing: e.missing, picked: epPicked.has(e.id) }">
          <div class="poster" @click="epClick($event, e, i)">
            <img v-if="e.thumb" :src="picture(e.thumb, 480)" loading="lazy" alt="" @load="($event.target as HTMLElement).classList.add('in')">
            <div v-if="e.viewOffset && e.duration" class="bar"><i :style="{ width: Math.min(100, e.viewOffset / e.duration * 100) + '%' }"></i></div>
            <span v-if="e.missing" class="gone" :title="t('The file is gone from disk; the item is in the library’s trash')" :aria-label="t('Unavailable')"><Icon name="trash" /></span>
            <span v-if="e.viewCount" class="seen" :title="t('Watched')"><Icon name="check" /></span>
            <span class="pick" role="checkbox" :aria-checked="epPicked.has(e.id)" :title="t('Select')" :aria-label="t('Select')" @click.stop="pickEp(i, $event)"></span>
            <button v-if="!e.missing" class="play" :title="t('Play')" :aria-label="t('Play')" @click.stop="play(e, resumeAt(e))"><Icon name="play" /></button>
            <!-- (its "⋯": watched, watchlist, edit …, as a poster's and the classic app's episode cards have) -->
            <button v-if="session.me?.admin" type="button" class="edit" :title="t('Edit details')" :aria-label="t('Edit details')" @click.stop="editingEp = e.id"><Icon name="edit" /></button>
            <ItemMenu :item="e" card selectable @changed="reload" @removed="reload" @select="pickEp(i, { shiftKey: false })" />
          </div>
          <RouterLink :to="'/item/' + e.id" class="t" :title="e.title" @click.capture="epTitleClick($event, i)">{{ e.title }}</RouterLink>
          <div class="s" :class="{ 'gone-word': e.missing }">{{ [e.missing ? t('Unavailable') : '', e.index ? t('Episode {n}', { n: e.index }) : '', fmtDur(e.duration), resumeAt(e) ? t('stopped at {time}', { time: fmtTime(resumeAt(e)) }) : ''].filter(Boolean).join(' · ') }}</div>
          <p v-if="e.summary" class="ep-plot">{{ e.summary }}</p>
        </div>
      </div>
      <div v-if="part + 1 < parts.length" class="parts-next"><button type="button" @click="pickPart(part + 1, true)">{{ t('Continue with {range}', { range: parts[part + 1].name }) }}</button></div>
      <section v-if="cast.length" class="row">
        <div class="row-head"><h2>{{ t('Cast') }}</h2></div>
        <div class="strip">
          <RouterLink v-for="(p, i) in cast" :key="i" class="person" :to="{ path: '/person/' + encodeURIComponent(p.key || 'byname'), query: { name: p.name || '' } }">
            <img v-if="p.thumb || p.photo" :src="p.thumb ? picture(p.thumb) : p.photo" alt="" loading="lazy" referrerpolicy="no-referrer">
            <div v-else class="initials">{{ initials(p.name) }}</div>
            <b>{{ p.name }}</b>
            <div v-if="p.role" class="dim">{{ p.role }}</div>
            <div v-if="(p.count || 0) > 1" class="dim">{{ t('{n} in this library', { n: p.count || 0 }) }}</div>
          </RouterLink>
        </div>
      </section>
      <PosterRow v-for="[r, of] in releases" :key="r" :title="releaseName(r, true)" :items="of" />
      <template v-if="it.type === 'album' && kids.length">
        <h2 class="gap-top">{{ t('Songs') }}</h2>
        <div class="episodes songs">
          <div v-for="(e, i) in kids" :key="e.id" class="ep li" :class="{ missing: e.missing }">
            <div class="grow">
              <RouterLink :to="'/item/' + e.id"><b>{{ e.index ? `${e.index}. ${e.title}` : e.title }}</b></RouterLink>
              <div class="dim">{{ [e.missing ? t('Unavailable') : '', fmtDur(e.duration), e.viewCount ? t('✓ watched') : '', resumeAt(e) ? t('stopped at {time}', { time: fmtTime(resumeAt(e)) }) : ''].filter(Boolean).join(' · ') }}</div>
              <div v-if="e.summary" class="ep-plot">{{ e.summary }}</div>
            </div>
            <span v-if="e.missing" class="gone-ico" :title="t('The file is gone from disk; the item is in the library’s trash')"><Icon name="close" /></span>
            <button v-else class="primary small" :title="t('Play')" :aria-label="t('Play')" @click="playSong(i)">▶</button>
          </div>
        </div>
      </template>
      <PosterRow v-if="chapters.length" :title="t('Chapters')" :items="[]">
        <div v-for="c in chapters" :key="c.index" class="card wide extra">
          <div class="poster" @click="play(it, c.start / 1000)">
            <img v-if="c.thumb" :src="c.thumb" loading="lazy" alt="" @load="($event.target as HTMLElement).classList.add('in')">
            <button type="button" class="play" :title="t('Play')" :aria-label="t('Play')" @click.stop="play(it, c.start / 1000)"><Icon name="play" /></button>
          </div>
          <div class="t" :title="chapterName(c.title)">{{ chapterName(c.title) }}</div>
          <div class="s">{{ fmtTime(c.start / 1000) }}</div>
        </div>
      </PosterRow>
      <!-- The video files beside the movie (making-of, deleted scenes …), then the online videos (played from YouTube). -->
      <PosterRow v-if="extras.length || onlineVideos.length" :title="t('Extras')" :items="[]">
        <div v-for="e in extras" :key="e.id" class="card wide extra">
          <div class="poster" @click="play(e, 0)">
            <img v-if="e.thumb" :src="picture(e.thumb, 480)" loading="lazy" alt="" @load="($event.target as HTMLElement).classList.add('in')">
            <button type="button" class="play" :title="t('Play')" :aria-label="t('Play')" @click.stop="play(e, 0)"><Icon name="play" /></button>
          </div>
          <div class="t" :title="t(e.title)">{{ t(e.title) }}</div>
          <div class="s">{{ [t(EXTRA_TYPES[e.extraType || ''] || 'Extra'), fmtDur(e.duration)].filter(Boolean).join(' · ') }}</div>
        </div>
        <div v-for="v in onlineVideos" :key="v.key" class="card wide extra">
          <div class="poster" @click="playOnline(v)">
            <img :src="`https://i.ytimg.com/vi/${encodeURIComponent(v.key)}/mqdefault.jpg`" loading="lazy" alt="" referrerpolicy="no-referrer" @load="($event.target as HTMLElement).classList.add('in')">
            <button type="button" class="play" :title="t('Play')" :aria-label="t('Play')" @click.stop="playOnline(v)"><Icon name="play" /></button>
          </div>
          <div class="t" :title="v.name">{{ v.name || t('Trailer') }}</div>
          <div class="s">{{ [t(ONLINE_TYPES[v.type || ''] || 'Extra'), t('online')].join(' · ') }}</div>
        </div>
      </PosterRow>
      <PosterRow v-for="h in related" :key="h.hubIdentifier + h.title" :title="t(h.title)" :items="h.Metadata || []" />
      <EditDetails v-if="editing" :id="it.id" @close="editing = false" @saved="load" />
      <EditDetails v-if="editingEp" :id="editingEp" @close="editingEp = 0" @saved="reload" />
      <PickBar v-if="pickedEps.length" :items="pickedEps" :changed="() => reload()" @clear="clearEpPicks" @all="pickAllEps" />
      <Modal v-if="watchingOnline" :title="watchingOnline.name || t('Trailer')" wide @close="watchingOnline = null">
        <div class="yt"><iframe :src="`https://www.youtube-nocookie.com/embed/${encodeURIComponent(watchingOnline.key)}?autoplay=1&rel=0`" :title="watchingOnline.name || 'Trailer'"
          allow="autoplay; encrypted-media; picture-in-picture; fullscreen" allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe></div>
        <p class="dim small">{{ t('Online video from {site}', { site: watchingOnline.site || 'YouTube' }) }}</p>
      </Modal>
    </template>
  </div>
</template>
