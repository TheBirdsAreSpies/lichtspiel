<script setup lang="ts">
// The player: the whole window, own controls over a <video>. The server decides how a file plays
// (GET …/decision): as it is (the file itself, the browser seeks in it), or repackaged / converted as a
// stream that starts at the seek point (stream.mp4?offset=…), so one seek bar covers the whole video either way.
// Progress goes to the server every 10 s and on pause and leaving (/:/timeline). An episode goes on with the next.
// A movie split over files plays its parts one after the other, still with one seek bar.
// ⚙ has the quality, speed, night mode and whether the next episode plays by itself; chapters, intro, recap
// and credits are marked on the seek bar, with buttons to skip the intro / recap and the credits. At the end
// (or on "Skip credits") the next episode comes after a countdown; after a few in a row without anyone
// touching anything, the player asks whether somebody is still watching.
// The sleep timer (⚙) pauses after some minutes or stops at the end of the title; ? lists the keys.
// With a Chromecast (cast.ts) the TV plays and these controls steer it. Watching together (together.ts),
// play, pause, a jump and the next episode go to the room, and what the others do comes back every 2 s.
// The owner can move a subtitle's timing (subtitle menu). "What happened so far" (?until=…&then=…) plays
// the end of the episode before without saving anything, then goes on to the episode.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter, type LocationQuery } from 'vue-router';
import { playing } from '../pip';
import { api, get, list, picture, pref, savePref, session, ticket, withTicket, type Container, type Item, type Stream, type Subtitle } from '../api';
import { chapterName, fmtClock, fmtNum, fmtTime, resumeAt } from '../format';
import { t } from '../i18n';
import Icon from '../components/Icon.vue';
import { toast } from '../toast';
import { airQuery } from '../onAir';
import { nextInQueue, queue, sameFile, saveQueue, upQueue, watching } from '../queue';
import { tg, tgLeave, tgSend, type Room } from '../together';
import Modal from '../components/Modal.vue';
import RoomGuests from '../components/RoomGuests.vue';
import TogetherPeople from '../components/TogetherPeople.vue';
import { cast, castHooks, castLoad, castMute, castPause, castPick, castSeek, castStop, castToggle, castUrl, castVolume, initCast } from '../cast';
import { CLIENT_CODECS } from '../codecs';
import { audioCode, audioName, chooseTracks as pickTracks, rememberTracks, subCode, subName } from '../tracks';

const props = defineProps<{ id: string, query: LocationQuery }>();
// The address the player was opened with (kept while it plays on in the small window on other pages).
const route = { query: props.query };
const router = useRouter();
// The next title: a new address, or while only the small window shows, a new player there.
function goPlay(item: string | number, query: LocationQuery) {
  const id = String(item);
  if (playing.small) { playing.query = query; playing.id = id; return; }
  router.replace({ name: 'play', params: { id }, query });
}
const video = ref<HTMLVideoElement | null>(null);
const box = ref<HTMLElement | null>(null);

// Before a movie started from its beginning (not together, not on a TV): the pre-roll videos the owner set
// (Server settings → Library → Before a movie), each until its end, "Next video" or "Skip" ("Skip all").
// They play in a video of their own over the film's, which waits.
const pre = ref<{ url: string, several: boolean } | null>(null);
const preVideo = ref<HTMLVideoElement | null>(null);
let preDone: ((go: boolean) => void) | null = null;
let gone = false; // the player was left (also while a pre-roll played)
function preEnd(go: boolean) { const d = preDone; preDone = null; pre.value = null; if (d) d(go); }
async function playPrerolls() {
  let urls: string[] = [];
  try { urls = (await get<{ urls?: string[] }>('/api/preroll')).urls || []; } catch { return; }
  for (const url of urls) {
    const go = await new Promise<boolean>(done => { preDone = done; pre.value = { url, several: urls.length > 1 }; });
    if (!go) return;
  }
}
watch(preVideo, el => { if (el) el.play().catch(() => preEnd(true)); });
const it = ref<Item | null>(null);
const error = ref('');
const method = ref<'direct' | 'remux' | 'transcode'>('direct');
const offset = ref(0); // where a converted stream starts in the video (s)
const now = ref(0); // the position in the whole video (s)
const buffered = ref(0);
const paused = ref(true);
const waiting = ref(true);
const muted = ref(false);
const volume = ref(1);
const full = ref(false);
const idle = ref(false);
const menu = ref<'' | 'subs' | 'audio' | 'settings' | 'chapters'>('');
const page = ref<'main' | 'quality' | 'speed' | 'sleep'>('main'); // the page of ⚙ that shows
const audio = ref<number | null>(null); // the audio stream's index, null = the file's default (its first)
// The track asked of the server: none for the first, which plays as the file is (directly where it can).
const audioAsked = computed(() => (audio.value !== null && audio.value !== audios.value[0]?.index ? audio.value : null));
const sub = ref(-1); // the text subtitle shown (index in subs), -1 = none
const burn = ref<number | null>(null); // the picture subtitle burned into the video (index in subs)
const part = ref(0); // the file of a split movie that plays
const base = ref(0); // where that file starts in the whole movie (s)
const stopped = ref(false); // the owner stopped this playback (from the dashboard)
const stoppedMsg = ref('');
const stoppedScreen = ref(false); // stopped because the screen time is up or it is bedtime
let screenWarned = 99; // the fewest minutes left already said
const upNext = ref<Item | null>(null); // the next episode (looked up when the video starts)
let tk = '';
// "What happened so far": this is the episode before, played up to `until` (s), then `then` from `at`.
// Watching a channel (ChannelsView): no resume point, and after the title what is on then.
const onChannel = typeof route.query.channel === 'string' ? route.query.channel : '';
const catchUp = route.query.until && route.query.then ? { until: Number(route.query.until), then: String(route.query.then), at: Number(route.query.at) || 0 } : null;
let timer = 0;
let idleTimer = 0;
let loadSeq = 0;
// The break before this title on a channel: seconds left, null = none.
const airAt = onChannel ? Number(route.query.air) || 0 : 0;
const breakLeft = ref<number | null>(airAt > Date.now() ? Math.ceil((airAt - Date.now()) / 1000) : null);
let breakTimer = 0, breakOver = () => {};
function waitForAir() {
  return new Promise<void>(ok => {
    breakOver = () => { clearInterval(breakTimer); breakLeft.value = null; ok(); };
    breakTimer = window.setInterval(() => {
      const left = Math.ceil((airAt - Date.now()) / 1000);
      if (left <= 0) breakOver(); else breakLeft.value = left;
    }, 500);
  });
}

const PICTURE_SUBS = ['pgs', 'dvd_sub', 'dvb_sub', 'xsub', 'vobsub', 'hdmv'];
const media = computed(() => (it.value && it.value.Media && it.value.Media[0]) || null);
const duration = computed(() => ((it.value && it.value.duration) || 0) / 1000 || (video.value && isFinite(video.value.duration) ? video.value.duration + offset.value : 0));
const audios = computed<Stream[]>(() => ((media.value && media.value.streams) || []).filter(s => s.kind === 'audio'));
const subs = computed<Subtitle[]>(() => (media.value && media.value.subtitles) || []);
// Subtitles made of pictures (Blu-ray, DVD) can't be shown as text: the server burns them into the video.
const isPicture = (s?: Subtitle) => !!s && !!s.embedded && PICTURE_SUBS.some(k => String(s.codec || '').toLowerCase().includes(k));
// A movie split over files: how long each part is (s). Only when every length is known.
const parts = computed(() => ((media.value && media.value.Part) || []).map(x => (x.duration || 0) / 1000));
const split = computed(() => parts.value.length > 1 && parts.value.every(d => d > 0));
const partStart = (n: number) => parts.value.slice(0, n).reduce((a, b) => a + b, 0);
const title = computed(() => (it.value ? (it.value.type === 'episode' ? it.value.grandparentTitle : it.value.title) : ''));
// The movie's or show's logo, when it has one, instead of its name (a show without one: the name).
const logoBroken = ref(false);
const titleLogo = computed(() => {
  const i = it.value; if (!i || logoBroken.value) return '';
  const url = i.type === 'episode' ? (i.grandparentRatingKey ? `/library/metadata/${i.grandparentRatingKey}/logo` : '') : i.type === 'movie' ? i.clearLogo || '' : '';
  return url ? picture(url) : '';
});
// Logos cover about the same area whatever their shape: at the same height one in several lines looks tiny beside a wide one.
function logoSize(e: Event) {
  const i = e.target as HTMLImageElement;
  if (i.naturalHeight) i.style.height = Math.round(Math.sqrt(10500 * i.naturalHeight / i.naturalWidth)) + 'px';
}
watch(() => it.value && it.value.id, () => { logoBroken.value = false; });
const subLine = computed(() => {
  const i = it.value; if (!i) return '';
  return i.type === 'episode' ? `${catchUp ? t('What happened so far') + ' · ' : ''}${t('S{n}', { n: i.parentIndex || 0 })}${t('E{n}', { n: i.index || 0 })} · ${i.title}`
    : i.type === 'track' ? [i.grandparentTitle, i.parentTitle].filter(Boolean).join(' · ') : i.year ? String(i.year) : '';
});
// A song has no picture: its cover stays on the screen.
const cover = computed(() => (it.value && it.value.type === 'track' ? picture(it.value.thumb) || undefined : undefined));

// ---- the words of a song: lines that follow the music (an .lrc file, t in ms) or just the text
interface Lyrics { synced?: boolean, lines: { t?: number, text?: string }[] }
const lyrics = ref<Lyrics | null>(null);
const lyricsOn = ref((() => { try { return localStorage.getItem('lyricsOn') !== '0'; } catch { return true; } })());
const lyricsBox = ref<HTMLElement | null>(null);
function loadLyrics(i: Item) {
  lyrics.value = null;
  if (i.type !== 'track') return;
  get<Lyrics>(`/library/metadata/${i.id}/lyrics`).then(l => { if (it.value === i && l.lines && l.lines.length) lyrics.value = l; }).catch(() => { /* a song without words */ });
}
function toggleLyrics() {
  if (!lyrics.value) { say(t('No lyrics for this song')); return; }
  lyricsOn.value = !lyricsOn.value;
  try { localStorage.setItem('lyricsOn', lyricsOn.value ? '1' : '0'); } catch { /* private window */ }
}
// The line sung now, kept in the middle.
const lyricLine = computed(() => {
  const l = lyrics.value; if (!l || !l.synced) return -1;
  const ms = now.value * 1000;
  let cur = -1;
  l.lines.forEach((x, n) => { if (x.t !== undefined && x.t <= ms) cur = n; });
  return cur;
});
watch([lyricLine, lyricsOn], () => {
  setTimeout(() => {
    const box = lyricsBox.value, p = box && lyricLine.value >= 0 ? box.children[lyricLine.value] as HTMLElement | undefined : undefined;
    if (box && p) box.scrollTop = p.offsetTop - box.clientHeight / 2 + p.clientHeight / 2;
  }, 0);
});

// ---- the system's media keys and lock screen
function mediaSession(i: Item) {
  if (!('mediaSession' in navigator)) return;
  try {
    const art = i.type === 'episode' && i.grandparentThumb ? i.grandparentThumb : i.thumb;
    navigator.mediaSession.metadata = new MediaMetadata({ title: i.title,
      artist: i.type === 'episode' ? `${i.grandparentTitle} · ${t('S{n}', { n: i.parentIndex || 0 })}${t('E{n}', { n: i.index || 0 })}` : i.type === 'track' ? (i.grandparentTitle || '') : (i.year ? String(i.year) : ''),
      album: i.type === 'track' ? (i.parentTitle || '') : '', artwork: art ? [{ src: new URL(picture(art), location.href).href, sizes: '300x450', type: 'image/jpeg' }] : [] });
    const on = (a: MediaSessionAction, f: MediaSessionActionHandler) => { try { navigator.mediaSession.setActionHandler(a, f); } catch { /* not offered by this browser */ } };
    on('play', () => { if (paused.value) toggle(); }); on('pause', () => { if (!paused.value) toggle(); });
    on('seekbackward', () => skip(-10)); on('seekforward', () => skip(30));
    on('seekto', d => { if (typeof d.seekTime === 'number') seek(d.seekTime); }); on('nexttrack', () => { if (hasNext.value) finish(); });
  } catch { /* older browser */ }
}

const CODECS = CLIENT_CODECS;

/** Loads the video at `at` seconds (a converted stream: asks for a new one starting there). */
async function load(at: number) {
  const i = it.value, v = video.value;
  if (!i || !v) return;
  const seq = ++loadSeq;
  waiting.value = true;
  // Settings of the account (Settings → Web in the classic app): quality, and a video not bigger than it plays as it is.
  let q = pref('quality', 'original');
  const want = Number((/^(\d+)p/.exec(q) || [])[1]) || 0, have = Number(media.value && media.value.height) || 0;
  if (want && have && have <= want && pref('keepSmall', '1') !== '0') q = 'original';
  // A Chromecast plays H.264 up to 1080p for sure (the codecs the browser plays don't count there).
  const casting = cast.on;
  if (casting && q === 'original' && have > 1080) q = '1080p-20';
  // Which part of a split movie the position is in; `at` becomes the time inside that part.
  let p = 0;
  if (split.value) while (p < parts.value.length - 1 && at >= partStart(p + 1)) p++;
  part.value = p; base.value = split.value ? partStart(p) : 0;
  at = Math.max(0, at - base.value);
  const extra = (CODECS && !casting ? `&videoCodecs=${CODECS}` : '') + (audioAsked.value !== null ? `&audio=${audioAsked.value}` : '') + (p ? `&part=${p}` : '')
    + (burn.value !== null ? `&subtitle=${burn.value}` : '');
  let d: { method: 'direct' | 'remux' | 'transcode', allowed: boolean, start?: number };
  try {
    d = await get<typeof d>(`/library/metadata/${i.id}/decision?quality=${q}&offset=${at.toFixed(3)}${extra}`);
    tk = await ticket('item=' + i.id);
  } catch (e) {
    // (A jump or another quality while the server is away: said, and the spinner goes; the first start says it
    // in the player's own error box.)
    if (seq !== loadSeq || gone) return;
    waiting.value = false;
    if (v.getAttribute('src')) say((e as Error).message); else throw e;
    return;
  }
  if (seq !== loadSeq) return;
  let m = audioAsked.value !== null && d.method === 'direct' ? 'remux' : d.method;
  const noDirect = pref('directPlay', '1') === '0' && m === 'direct' && d.allowed;
  if (noDirect) m = 'transcode';
  method.value = m;
  if (!d.allowed) say(t('Converting is switched off for your account, so this file may not play here.'));
  if (casting) { await toTv(i, m, at, q, extra, noDirect, p, d.start); return; }
  levelVolume();
  if (m === 'direct') {
    offset.value = 0;
    v.src = withTicket(`/library/parts/${i.id}/file${p ? '?part=' + p : ''}`, tk);
    v.addEventListener('loadedmetadata', () => { v.currentTime = at; }, { once: true });
  } else {
    // A repackaged stream starts at the key frame before `at` (the server says where), a converted one at `at`.
    if (m === 'remux' && typeof d.start === 'number' && d.start <= at) at = d.start;
    offset.value = at;
    v.src = withTicket(`/video/transcode/${i.id}/stream.mp4?quality=${q}&offset=${at.toFixed(3)}${extra}${noDirect ? '&transcode=1' : ''}`, tk);
  }
  v.defaultPlaybackRate = v.playbackRate = speed.value;
  addSubtitles();
  v.play().catch(() => { waiting.value = false; paused.value = true; });
}

// On a TV: the same addresses, sent to it (as it is: the file, the TV seeks in it; else a stream from `at`).
// A text subtitle goes along (only with the first file of a split movie, as in the browser).
async function toTv(i: Item, m: string, at: number, q: string, extra: string, noDirect: boolean, p: number, start?: number) {
  const direct = m === 'direct';
  if (m === 'remux' && typeof start === 'number' && start <= at) at = start;
  offset.value = direct ? 0 : at;
  const path = direct ? `/library/parts/${i.id}/file${p ? '?part=' + p : ''}`
    : `/video/transcode/${i.id}/stream.mp4?quality=${q}&offset=${at.toFixed(3)}${extra}${noDirect ? '&transcode=1' : ''}`;
  const dev = '&X-Plex-Product=Chromecast&X-Plex-Device-Name=' + encodeURIComponent(cast.device);
  const container = String((media.value && media.value.container) || '').toLowerCase();
  const s = sub.value >= 0 && !p ? subs.value[sub.value] : null;
  const thumb = i.type === 'episode' && i.grandparentThumb ? i.grandparentThumb : i.thumb;
  const ok = await castLoad({
    url: castUrl(withTicket(path, tk)) + dev, type: direct && container === 'webm' ? 'video/webm' : 'video/mp4',
    title: i.type === 'episode' ? `${i.grandparentTitle} · ${nextName(i)}` : i.title, subtitle: subLine.value,
    image: thumb ? castUrl(picture(thumb)) : undefined, at: direct ? at : 0,
    sub: s ? { url: castUrl(withTicket(s.key + (direct ? '' : '?from=' + at.toFixed(1)), tk)), name: subName(s, sub.value), language: s.language || 'und',
      scale: (Number(pref('subSize', '100')) || 100) / 100, color: pref('subColor', '#ffffff'), background: pref('subBg', '1') === '1' } : undefined,
  });
  waiting.value = false;
  if (ok) report('playing'); else say(t('The TV could not play this video.'));
}
// While a TV plays, its position, pause and volume show here; the browser's own video is empty.
watch(() => cast.time, x => { if (cast.on) now.value = base.value + offset.value + x; });
watch(() => cast.paused, x => { if (!cast.on) return; paused.value = x; wake(); report(x ? 'paused' : 'playing'); });
watch(() => cast.buffering, x => { if (cast.on) waiting.value = x; });
watch(() => [cast.volume, cast.muted], () => { if (cast.on) { volume.value = cast.volume; muted.value = cast.muted; } });
// A TV takes over: the browser stops, the TV goes on from the same place; and back the other way.
function castStarted() {
  const v = video.value, at = now.value;
  if (v) { v.pause(); v.removeAttribute('src'); v.querySelectorAll('track').forEach(x => x.remove()); v.load(); }
  menu.value = '';
  if (it.value) load(at);
}
function castEnded() { if (it.value) load(now.value); }
const castFailed = () => say(t('The TV could not play this video.'));
Object.assign(castHooks, { started: castStarted, ended: castEnded, finished: () => ended(), failed: castFailed });

// ---- watching together
const others = computed(() => tg.members.filter(m => m.id !== (session.me && session.me.id)).map(m => m.name));
const inviting = ref(false);
let tgTimer = 0;
const tgSay = () => tgSend(now.value, paused.value);
watch(paused, () => { if (!(video.value && video.value.ended)) tgSay(); });
async function tgPoll() {
  if (!tg.code || !it.value) return;
  let st: Room;
  try { st = await get<Room>('/api/together/' + tg.code); } catch (e) { say((e as Error).message); tgLeave(); clearInterval(tgTimer); return; }
  const before = tg.members.map(m => m.name).join();
  tg.members = st.members;
  if (before && before !== tg.members.map(m => m.name).join()) say(t('Watching together: {names}', { names: tg.members.map(m => m.name).join(', ') }));
  if (st.seq <= tg.seq) return;
  tg.seq = st.seq; tg.quiet = Date.now() + 2000;
  // Another title: its own player, from where the room is.
  if (st.item !== it.value.id) { goPlay(st.item, { t: String(st.position / 1000), together: '1', ...(st.paused ? { paused: '1' } : {}) }); return; }
  const want = st.position / 1000;
  if (Math.abs(now.value - want) > 2) seek(want);
  const v = video.value;
  if (st.paused && !paused.value) { if (cast.on) castPause(); else if (v) v.pause(); }
  if (!st.paused && paused.value) {
    if (cast.on) castToggle();
    else if (v) v.play().catch(() => say(t('{who} pressed play — click the video to play along', { who: st.by || '?' })));
  }
}

// Text subtitles as <track>s; a converted stream starts at the seek point, so their times move by as much.
// They belong to the first file of a split movie (a later part would show them at the wrong time).
let tracks: number[] = []; // the subtitle (index in subs) of each <track>
let subRev = 0; // set when a subtitle's timing changed, so the browser fetches it again
function addSubtitles() {
  const v = video.value; if (!v) return;
  v.querySelectorAll('track').forEach(tr => tr.remove());
  tracks = [];
  if (part.value) return;
  subs.value.forEach((s, i) => {
    if (isPicture(s)) return;
    tracks.push(i);
    const el = document.createElement('track');
    el.kind = 'subtitles'; el.label = subName(s, i); el.srclang = (s.language || 'und').slice(0, 2);
    el.src = withTicket(s.key + (subRev ? '?r=' + subRev : ''), tk);
    const shift = offset.value;
    el.addEventListener('load', () => {
      if (shift > 0 && el.track.cues) for (const c of Array.from(el.track.cues)) { c.startTime = Math.max(0, c.startTime - shift); c.endTime = Math.max(0, c.endTime - shift); }
    }, { once: true });
    el.addEventListener('error', () => { if (i === sub.value) say(t('This subtitle can’t be shown here.')); }, { once: true });
    v.append(el);
  });
  showSub();
}
function showSub() {
  const v = video.value; if (!v) return;
  Array.from(v.textTracks).forEach((tr, n) => {
    tr.mode = tracks[n] === sub.value ? 'showing' : 'disabled';
    tr.oncuechange = () => placeCues();
  });
  placeCues();
}
// Where the lines sit: Settings → Subtitle position lifts them above the bottom, and while the controls
// are shown they move up above those, so they are not hidden behind the seek bar.
function placeCues() {
  const v = video.value; if (!v) return;
  const up = Number(pref('subLift', '0')) || 0;
  const bar = !idle.value && bottom.value ? bottom.value.offsetHeight : 0;
  const h = v.clientHeight || 1;
  for (const tr of Array.from(v.textTracks)) {
    if (tr.mode !== 'showing') continue;
    for (const c of Array.from(tr.activeCues || []) as VTTCue[]) {
      if (bar && bar / h < 0.5) { c.snapToLines = false; c.lineAlign = 'end'; c.line = Math.round((1 - bar / h) * 100) - 2 - up * 5; }
      else if (up) { c.snapToLines = true; c.lineAlign = 'start'; c.line = -(1 + up); }
      else { c.snapToLines = true; c.lineAlign = 'start'; c.line = 'auto'; }
    }
  }
}

// The audio and subtitles a video starts with (tracks.ts: what was chosen for its movie or show, else Settings →
// Playback); a picture subtitle is burned in (when Settings → Playback allows it).
function chooseTracks() {
  if (!it.value) return;
  const c = pickTracks(it.value, s => !isPicture(s) || burnOk());
  if (c.audio > 0) audio.value = audios.value[c.audio].index ?? null;
  sub.value = c.sub;
  if (sub.value >= 0 && isPicture(subs.value[sub.value])) { if (burnOk()) burn.value = sub.value; sub.value = -1; }
}
const burnOk = () => pref('burnSubs', 'auto') === 'auto';
// Size, colour and background of the subtitles, as CSS variables for video::cue.
const cueStyle = computed(() => ({
  '--cue': pref('subSize', '100') + '%',
  '--cue-color': pref('subColor', '#ffffff'),
  '--cue-bg': pref('subBg', '1') === '1' ? 'rgba(0,0,0,.55)' : 'transparent',
}));
const SUB_SIZES = [['75', 'Small'], ['100', 'Normal'], ['130', 'Large'], ['170', 'Very large']];
function setSubSize(v: string) { savePref('subSize', v).catch(() => {}); }
const notice = ref('');
let noticeTimer = 0;
function say(text: string) { notice.value = text; clearTimeout(noticeTimer); noticeTimer = window.setTimeout(() => { notice.value = ''; }, 5000); }
function setSub(i: number) {
  menu.value = '';
  const before = burn.value, s = subs.value[i];
  burn.value = null;
  if (isPicture(s)) {
    if (!burnOk()) { say(t('This subtitle is made of pictures; turn on burning in under Settings → Playback.')); i = -1; }
    else { burn.value = i; i = -1; }
  }
  sub.value = i;
  rememberTracks(it.value, { subtitle: subCode(i >= 0 ? s : burn.value !== null ? subs.value[burn.value] : null) });
  showSub();
  if (cast.on && before === burn.value) load(now.value); // the TV gets the subtitle with the video
  savePref('subLang', s && (i >= 0 || burn.value !== null) ? s.language || '' : '').catch(() => {});
  // A burned-in picture comes or goes: the video is fetched again from here.
  if (before !== burn.value) load(now.value);
}
// Subtitle timing (owner): listen to the sound and move the lines onto the speech, or nudge by hand.
// The server keeps the shift with the subtitle, so it holds for everybody and every app.
const canTime = computed(() => !!session.me?.admin && sub.value >= 0 && !part.value);
async function syncSub() {
  const s = subs.value[sub.value]; if (!s) return;
  menu.value = '';
  notice.value = t('Listening to the sound … this takes a moment'); clearTimeout(noticeTimer);
  try {
    const r = await api<{ applied: boolean, message?: string, offsetMs: number, scale: number }>('POST', s.key + '/sync');
    if (!r.applied) { say(t(r.message || '')); return; }
    s.offsetMs = r.offsetMs; subRev = Date.now(); addSubtitles();
    say(t('Subtitles moved by {s} s', { s: fmtNum(r.offsetMs / 1000, 1) }) + (Math.abs(r.scale - 1) > 1e-6 ? ' · ' + t('and stretched for another frame rate') : ''));
  } catch (e) { say((e as Error).message); }
}
async function nudgeSub(ms: number | null) {
  const s = subs.value[sub.value]; if (!s) return;
  try {
    const r = await api<{ offsetMs?: number }>('PUT', s.key + '/timing', ms === null ? { reset: true } : { delta_ms: ms });
    s.offsetMs = r.offsetMs || null; subRev = Date.now(); addSubtitles();
    say(ms === null ? t('Subtitle timing reset') : t('Subtitles moved by {s} s', { s: fmtNum((r.offsetMs || 0) / 1000, 1) }));
  } catch (e) { say((e as Error).message); }
}
function setAudio(a: Stream | null) {
  menu.value = '';
  audio.value = a ? (a.index ?? null) : null;
  // "Default audio" is not kept for the title, as in the classic player.
  if (a) rememberTracks(it.value, { audio: audioCode(a) });
  load(now.value);
}

// Quality (⚙): kept with the account (Settings → Playback); the video loads again from here.
const QUALITIES = [['original', 'Original quality'], ['1080p-20', '1080p 20 Mbps'], ['1080p-12', '1080p 12 Mbps'], ['1080p-8', '1080p 8 Mbps'],
  ['720p-4', '720p 4 Mbps'], ['720p-3', '720p 3 Mbps'], ['720p-2', '720p 2 Mbps'], ['480p-1.5', '480p 1.5 Mbps'], ['320p-0.7', '320p 0.7 Mbps']];
const quality = computed(() => pref('quality', 'original'));
const qualityName = (v: string) => { const q = QUALITIES.find(x => x[0] === v); return !q ? v : v === 'original' ? t(q[1]) : q[1].replace(/\d+\.\d+/, n => fmtNum(Number(n))); };
function setQuality(v: string) {
  menu.value = '';
  if (v === quality.value) return;
  savePref('quality', v).catch(() => {});
  load(now.value);
}
// Whether the next episode (or what comes next in a playlist) plays by itself after a countdown.
const autoNext = computed(() => pref('autoNext', '1') !== '0');
const hasNext = computed(() => !!it.value && (it.value.type === 'episode' || !!route.query.queue || upQueue.list.length > 0 || (it.value.type === 'track' && !!upNext.value)));

// Speed (⚙, or < and >): kept with the account, like in the classic app.
const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const speed = ref(SPEEDS.includes(Number(pref('speed', '1'))) ? Number(pref('speed', '1')) : 1);
const speedName = (x: number) => (x === 1 ? t('Normal speed') : fmtNum(x) + '×');
function setSpeed(x: number, tell = false) {
  speed.value = x;
  const v = video.value; if (v) v.defaultPlaybackRate = v.playbackRate = x;
  savePref('speed', String(x)).catch(() => {});
  if (tell) say(t('Speed: {speed}', { speed: speedName(x) }));
}

// Night mode (⚙): a compressor evens out the sound, so explosions don't boom and voices stay clear. "Level the
// volume" (Settings → Account) brings measured videos to about -23 LUFS. Both go through one sound graph,
// made the first time one is needed; the same filter values as in the classic app.
const night = ref(pref('nightMode', '0') === '1');
let sound: { ctx: AudioContext, gain: GainNode, comp: DynamicsCompressorNode } | null = null;
function soundGraph() {
  if (sound) return sound;
  const ctx = new AudioContext(), gain = ctx.createGain();
  ctx.createMediaElementSource(video.value!).connect(gain);
  const comp = ctx.createDynamicsCompressor();
  comp.threshold.value = -32; comp.knee.value = 12; comp.ratio.value = 6; comp.attack.value = 0.005; comp.release.value = 0.3;
  const makeup = ctx.createGain();
  makeup.gain.value = 0.5;
  const limit = ctx.createDynamicsCompressor();
  limit.threshold.value = -2; limit.knee.value = 0; limit.ratio.value = 20; limit.attack.value = 0.001; limit.release.value = 0.1;
  comp.connect(makeup); makeup.connect(limit); limit.connect(ctx.destination);
  return (sound = { ctx, gain, comp });
}
function soundRoute() {
  const g = soundGraph();
  g.gain.disconnect();
  g.gain.connect(night.value ? g.comp : g.ctx.destination);
  g.ctx.resume().catch(() => {});
}
function levelVolume() {
  const i = it.value; if (!i) return;
  const on = pref('levelVolume', '0') === '1' && typeof i.loudness === 'number';
  if (!on && !sound && !night.value) return;
  try {
    soundGraph().gain.gain.value = on ? Math.min(2, Math.max(0.3, Math.pow(10, (-23 - (i.loudness as number)) / 20))) : 1;
    soundRoute();
  } catch { /* the video just plays at its own volume */ }
}
function setNight(on: boolean) {
  menu.value = '';
  night.value = on;
  savePref('nightMode', on ? '1' : '0').catch(() => {});
  try { soundRoute(); } catch { night.value = false; say(t('Night mode does not work in this browser.')); return; }
  say(on ? t('Night mode on: loud parts are quieter, voices are clearer.') : t('Night mode off'));
}

// Chapters of the file, and the intro, recap and credits the server knows (s, in the whole video).
const chapters = ref<{ at: number, title: string }[]>([]);
const span = (m?: { start: number, end: number }) => (m && m.end > m.start ? [m.start / 1000, m.end / 1000] as [number, number] : null);
const intro = computed(() => span(it.value?.intro));
const recap = computed(() => span(it.value?.recap));
const credits = computed(() => (it.value?.credits || []).map(ms => ms / 1000));
const at = (s: number) => (duration.value ? Math.min(100, (s / duration.value) * 100) : 0);
const chapterAt = (s: number) => (chapters.value.length > 1 ? [...chapters.value].reverse().find(c => c.at <= s) || null : null);
// "Skip intro" / "Skip recap" while they run; "Skip credits" (or on to what comes next) while the credits do.
const skipBtn = computed<{ label: string, to: number } | null>(() => {
  const n = now.value, d = duration.value;
  if (catchUp) return { label: t('On to the episode ▸'), to: -2 };
  for (const [m, label] of [[intro.value, 'Skip intro'], [recap.value, 'Skip recap']] as const) if (m && n >= m[0] && n < m[1] - 1) return { label: t(label), to: m[1] };
  if (d && credits.value.some(c => n >= c) && n < d - 3) {
    const nxt = (route.query.queue ? queue.items[0] : null) || (upQueue.list[0] as Item | undefined) || (route.query.queue ? null : upNext.value);
    return { label: !nxt ? t('Skip credits') : nxt.type === 'episode' ? t('Next episode ▸') : t('Play next ▸'), to: -1 };
  }
  return null;
});
// A skip button that just came up stays 10 s even when the controls fade out, then goes with them.
const skipFresh = ref(false);
let freshTimer = 0;
watch(() => skipBtn.value && skipBtn.value.label, (l, was) => {
  if (!l || l === was) return;
  skipFresh.value = true; clearTimeout(freshTimer);
  freshTimer = window.setTimeout(() => { skipFresh.value = false; }, 10000);
});
function doSkip() {
  const b = skipBtn.value; if (!b) return;
  if (b.to === -2) catchUpDone(); else if (b.to >= 0) seek(b.to); else finish();
}
// The time and chapter under the pointer on the seek bar, and a still from the server (rounded to 10 s,
// asked for once the pointer rests a moment; shown only when it has loaded, so no empty box flickers).
const tip = ref<{ x: number, text: string } | null>(null);
const still = ref('');
let stillWant: number | null = null, stillTimer = 0;
function hover(e: MouseEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  const f = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)), s = f * duration.value, c = chapterAt(s);
  const half = media.value ? 104 : 40;
  tip.value = { x: Math.max(half, Math.min(r.width - half, e.clientX - r.left)), text: fmtTime(s) + (c ? ' · ' + c.title : '') };
  const step = Math.floor(s / 10) * 10, i = it.value;
  if (!i || !media.value || !tk || stillWant === step) return;
  stillWant = step;
  clearTimeout(stillTimer);
  stillTimer = window.setTimeout(() => {
    const src = withTicket(`/library/parts/${i.id}/frame?t=${step}`, tk), pre = new Image();
    pre.onload = () => { if (stillWant === step) still.value = src; };
    pre.onerror = () => { if (stillWant === step) still.value = ''; };
    pre.src = src;
  }, 120);
}
function unhover() { if (pending.value !== null) return; tip.value = null; still.value = ''; stillWant = null; clearTimeout(stillTimer); }
// Click or drag anywhere on the bar (as in the classic player): the bar follows the pointer, the video
// seeks when it is let go.
const barTime = (e: PointerEvent) => {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * duration.value;
};
function barDown(e: PointerEvent) {
  if (e.button || !duration.value) return;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  pending.value = barTime(e); wake();
}
function barMove(e: PointerEvent) {
  hover(e);
  if (pending.value !== null) { pending.value = barTime(e); wake(); }
}
function barUp(e: PointerEvent) {
  if (pending.value === null) return;
  const to = barTime(e);
  pending.value = null;
  seek(to); wake();
}
function barCancel() { pending.value = null; unhover(); }

function seek(to: number) {
  const v = video.value; if (!v) return;
  to = Math.max(0, Math.min(duration.value ? duration.value - 1 : to, to));
  now.value = to;
  if (cast.on) { if (method.value === 'direct' && !split.value) castSeek(to); else load(to); tgSay(); return; }
  // Another part of a split movie: that file is loaded.
  const inPart = !split.value || (to >= base.value && (part.value === parts.value.length - 1 || to < partStart(part.value + 1)));
  if (!inPart) { load(to); return; }
  if (method.value === 'direct') { v.currentTime = to - base.value; tgSay(); return; }
  // Converted: within what has arrived already the stream itself seeks, else a new stream from there.
  const local = to - base.value - offset.value;
  if (local >= 0 && local <= buffered.value) v.currentTime = local;
  else load(to);
  tgSay();
}
const skip = (s: number) => seek(now.value + s);
function toggle() {
  if (cast.on) { castToggle(); return; }
  const v = video.value; if (!v) return;
  if (v.paused) v.play().catch(() => {}); else v.pause();
}
function setVolume(x: number) {
  if (cast.on) { castVolume(x); return; }
  const v = video.value; if (!v) return;
  v.volume = x; v.muted = x === 0;
  try { localStorage.setItem('volume', String(x)); } catch { /* none */ }
}
function toggleMute() { if (cast.on) { castMute(); return; } const v = video.value; if (v) v.muted = !v.muted; }
function toggleFull() {
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  else if (box.value) box.value.requestFullscreen().catch(() => say(t('Full screen is not available here.')));
}

function report(state: 'playing' | 'paused' | 'stopped', ms = Math.floor(now.value * 1000)) {
  const i = it.value; if (!i || catchUp) return Promise.resolve(); // "What happened so far" leaves no trace
  return api<{ stopped?: boolean, message?: string, screenTime?: boolean, minutesLeft?: number } | null>('POST', `/:/timeline?ratingKey=${i.id}&time=${ms}&state=${state}&client=web${onChannel ? '&channel=1' : ''}`)
    .then(r => {
      // The owner stopped this playback from the dashboard, or the screen time is up.
      if (r && r.stopped) {
        stopped.value = true; stoppedScreen.value = !!r.screenTime; stoppedMsg.value = r.message ? t(r.message) : '';
        video.value && video.value.pause(); castPause(); clearInterval(timer);
        return;
      }
      // Screen time running out: said at 5 minutes and at the last one.
      const left = r && r.minutesLeft;
      if (typeof left === 'number' && left <= 5 && left > 0) {
        const at = left <= 1 ? 1 : 5;
        if (at < screenWarned) { screenWarned = at; say(left <= 1 ? t('Screen time ends in a minute') : t('{n} minutes of screen time left today', { n: left })); }
      }
    }).catch(() => {});
}

// Not started from a playlist: what was left of one is forgotten.
if (!route.query.queue) queue.items = [];

// After an episode: the next one in its season, then the first of the next season. After a song: the next on its album.
async function nextEpisode(): Promise<Item | null> {
  const i = it.value; if (!i) return null;
  const from = i.type === 'episode' ? i.grandparentRatingKey : i.type === 'track' ? i.parentRatingKey : null;
  if (!from) return null;
  const all = list<Item>(await get(`/library/metadata/${from}/allLeaves`).catch(() => null));
  const at = all.findIndex(e => e.id === i.id);
  return at >= 0 ? all.slice(at + 1).find(e => !e.missing && !sameFile(e, i)) || null : null;
}
let done = false; // the end was reported already (not again when leaving)
// What comes next: the playlist's next, or the next episode (not after a playlist's end).
async function following(): Promise<Item | null> {
  // (A playlist's rest, then "Add to queue", then the next episode.)
  if (route.query.queue && queue.items[0]) return queue.items[0];
  if (upQueue.list[0]) return upQueue.list[0] as Item;
  if (route.query.queue) return null;
  return upNext.value || await nextEpisode().catch(() => null);
}
function playNext() {
  hideNext();
  const fromQueue = route.query.queue ? nextInQueue() : null;
  if (fromQueue) { goPlay(fromQueue.id, { t: String(Math.floor(resumeAt(fromQueue))), queue: '1' }); return; }
  const queued = upQueue.list.shift();
  if (queued) { saveQueue(); goPlay(queued.id, { t: '0' }); return; }
  const next = route.query.queue ? null : upNext.value;
  if (next) goPlay(next.id, { t: '0' });
  else close();
}
// The box at the end: "Up next" with a countdown (none when it doesn't play by itself), or "Are you still watching?".
const STILL_WATCHING_AFTER = 3, STILL_WATCHING_WAIT = 30;
const nextBox = ref<{ item: Item, still: boolean, left: number | null } | null>(null);
let countdown = 0;
function showNext(item: Item) {
  clearInterval(countdown);
  const still = autoNext.value && watching.autoRun >= STILL_WATCHING_AFTER;
  nextBox.value = { item, still, left: !autoNext.value ? null : still ? STILL_WATCHING_WAIT : 10 };
  if (nextBox.value.left === null) return;
  countdown = window.setInterval(() => {
    const b = nextBox.value; if (!b || b.left === null) return;
    if (--b.left > 0) return;
    if (b.still) { hideNext(); close(); return; }
    watching.autoRun++;
    playNext();
  }, 1000);
}
function hideNext() { clearInterval(countdown); nextBox.value = null; }
function cancelNext() { hideNext(); if (video.value && video.value.ended) close(); }
const nextName = (n: Item) => (n.type === 'episode' ? `${t('S{n}', { n: n.parentIndex || 0 })}${t('E{n}', { n: n.index || 0 })} · ${n.title}` : n.title);
// Any input (not just moving the mouse) shows that somebody is there.
const someone = () => { watching.autoRun = 0; };
const INPUT = ['pointerdown', 'keydown', 'touchstart', 'wheel'];
function ended() {
  if (catchUp) { catchUpDone(); return; }
  if (onChannel && !(split.value && part.value < parts.value.length - 1)) { onAir(); return; }
  // The next part of a split movie.
  if (split.value && part.value < parts.value.length - 1) { load(partStart(part.value + 1)); return; }
  // Stopped well before its end (the connection dropped): not counted as watched; the place is kept.
  if (!cast.on && duration.value && duration.value - now.value > 60) { report('paused'); say(t('The video stopped before its end. Your place was saved.')); return; }
  finish();
}
// The end, or "Skip credits" (which counts as watched to the end): what comes next, or close.
// (Cancelled during the credits, the box comes again at the very end.)
async function finish() {
  if (onChannel) { onAir(); return; }
  if (!done) { done = true; await report('stopped', Math.floor(duration.value * 1000)); }
  if (sleep.value && sleep.value.end) { sleep.value = null; close(); toast(t('Sleep timer: stopped after this title. Good night!'), 8000); return; } // the sleep timer stops here
  const next = await following();
  if (!next) { close(); return; }
  if (!route.query.queue) upNext.value = next;
  showNext(next);
}
// On a channel (?channel=): after a title, what is on now, from where it is (as on television).
async function onAir() {
  if (!done) { done = true; await report('stopped', Math.floor(duration.value * 1000)); }
  if (sleep.value && sleep.value.end) { sleep.value = null; close(); toast(t('Sleep timer: stopped after this title. Good night!'), 8000); return; }
  try {
    const r = await get<{ now: number, channel: { now: { start: number, offset: number, item: Item } | null } }>(`/api/channels/${onChannel}?hours=1`);
    const now = r.channel.now;
    if (now && !gone) { goPlay(now.item.id, { channel: onChannel, t: String(Math.floor(now.offset / 1000)), ...airQuery(now, r.now) }); return; }
  } catch { /* the channel is gone */ }
  close();
}
// "What happened so far" is over: on to the episode itself.
let caughtUp = false;
function catchUpDone() {
  if (!catchUp || caughtUp) return;
  caughtUp = true;
  goPlay(catchUp.then, { t: String(Math.floor(catchUp.at)) });
}
watch(now, n => { if (catchUp && n >= catchUp.until && !waiting.value) catchUpDone(); });

// The sleep timer: pauses after a number of minutes (clock time, the sound fading out over the last 20 s),
// or stops at the end of this episode or movie (at its credits when they are known, which then counts it
// as watched). It lasts over episodes (kept in `watching`) until it fires or the player is left. Any input
// while the sound fades switches it off again.
const SLEEP_MINUTES = [15, 30, 45, 60, 90, 120], SLEEP_FADE = 20;
const sleep = computed({ get: () => watching.sleep, set: v => { watching.sleep = v; } });
const sleepTick = ref(0); // counts the seconds, so what is shown follows the clock
let sleepVol: number | null = null, sleepTimer = 0;
const sleepLeft = () => (sleep.value && sleep.value.at ? Math.max(0, (sleep.value.at - Date.now()) / 1000) : 0);
const sleepLabel = computed(() => { void sleepTick.value; return !sleep.value ? t('Off') : sleep.value.end ? t('End of this title') : t('{n} min left', { n: Math.ceil(sleepLeft() / 60) }); });
const sleepLine = computed(() => { void sleepTick.value; return !sleep.value ? '' : sleep.value.end ? t('stops after this title') : t('sleep timer {time}', { time: fmtTime(sleepLeft()) }); });
// The fade turns the volume down without keeping it as the chosen volume; 1 puts it back.
function sleepFade(f: number) {
  const v = video.value; if (!v) return;
  if (f >= 1) { if (sleepVol === null) return; v.volume = sleepVol; sleepVol = null; return; }
  if (sleepVol === null) sleepVol = v.volume;
  v.volume = sleepVol * Math.max(0, f);
}
function setSleep(v: number | 'end' | null) {
  menu.value = '';
  sleepFade(1);
  sleep.value = v === null ? null : v === 'end' ? { end: true } : { at: Date.now() + v * 60000 };
  if (v !== null) say(t('Sleep timer: {when}', { when: sleepLabel.value }));
}
function sleepCheck() {
  sleepTick.value++;
  const sl = sleep.value, v = video.value;
  if (!sl || !v || !it.value) return;
  if (sl.end) {
    // The credits count as the end, like "Skip credits".
    if (credits.value.some(c => now.value >= c) && now.value < duration.value - 3 && !v.paused) finish();
    return;
  }
  const left = sleepLeft();
  if (left <= 0) { sleep.value = null; v.pause(); castPause(); sleepFade(1); hideNext(); menu.value = ''; say(t('Sleep timer: paused. Good night!')); return; }
  if (left <= SLEEP_FADE && !v.paused) sleepFade(left / SLEEP_FADE);
}
function sleepWake() { if (sleepVol !== null && sleep.value) { sleep.value = null; sleepFade(1); say(t('Sleep timer off')); } }

// Picture in picture (P); its button only where the browser has it.
const pipOk = !!(document as Document & { pictureInPictureEnabled?: boolean }).pictureInPictureEnabled;
function togglePip() {
  const v = video.value; if (!v || !document.pictureInPictureEnabled) return;
  if (document.pictureInPictureElement) { document.exitPictureInPicture().catch(() => {}); return; }
  // The video goes to the small window and the big player steps aside (back to the page before).
  v.requestPictureInPicture().then(() => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    menu.value = ''; close();
  }).catch(e => say((e as Error).message));
}
// The list of keyboard shortcuts (?, or ⚙ → Keyboard shortcuts).
const showKeys = ref(false);
const KEYS = [['Space / K', 'Play or pause'], ['← / J', 'Back 10 seconds'], ['→ / L', 'Forward 30 seconds'], ['Shift + ← / →', '1 minute back / forward'],
  ['↑ / ↓', 'Louder / quieter'], ['M', 'Mute'], ['F', 'Full screen'], ['P', 'Picture in picture'], ['C', 'Subtitles on / off'], ['Y', 'Lyrics on / off'], ['N', 'Next'],
  ['< / >', 'Slower / faster'], ['0 … 9', 'Jump to 0 % … 90 %'], ['Home / End', 'Start / near the end'], ['?', 'This list'], ['Esc', 'Close']];
// "Shift + ← / →" → keys in boxes, the words between them plain.
const keyParts = (k: string) => k.split(' ').map(x => ({ x, kbd: !['/', '+', '…'].includes(x) }));
let lastSub = -1;
function toggleSubs() {
  if (!subs.value.length) { say(t('No subtitles for this video')); return; }
  if (sub.value >= 0 || burn.value !== null) { lastSub = burn.value ?? sub.value; setSub(-1); say(t('Subtitles off')); return; }
  const text = subs.value.findIndex(s => !isPicture(s));
  setSub(lastSub >= 0 ? lastSub : text >= 0 ? text : 0);
  const on = burn.value ?? sub.value;
  if (on >= 0) say(t('Subtitles: {name}', { name: subName(subs.value[on], on) }));
}

function close() {
  if (window.history.state && window.history.state.back) router.back();
  else router.replace(it.value ? '/item/' + it.value.id : '/');
}

function wake() {
  idle.value = false;
  clearTimeout(idleTimer);
  idleTimer = window.setTimeout(() => { if (!paused.value && !menu.value && pending.value === null) idle.value = true; }, 3000);
}
function key(e: KeyboardEvent) {
  if (playing.small || e.ctrlKey || e.metaKey || e.altKey || (e.target as HTMLElement).tagName === 'INPUT' && (e.target as HTMLInputElement).type !== 'range') return;
  const v = video.value; if (!v) return;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (breakLeft.value !== null) { if (k === 'Escape' && !document.fullscreenElement) close(); return; }
  if (k === 'Escape') {
    if (showKeys.value) showKeys.value = false;
    else if (document.fullscreenElement) return; // the browser leaves full screen
    else if (menu.value) menu.value = '';
    else if (nextBox.value) cancelNext();
    else close();
  }
  else if (k === ' ' || k === 'k') toggle();
  else if (k === 'ArrowLeft' || k === 'j') skip(e.shiftKey ? -60 : -10);
  else if (k === 'ArrowRight' || k === 'l') skip(e.shiftKey ? 60 : 30);
  else if (k === 'ArrowUp' || k === 'ArrowDown') {
    const x = Math.min(1, Math.max(0, Math.round((volume.value + (k === 'ArrowUp' ? 0.05 : -0.05)) * 100) / 100));
    setVolume(x); say(t('Volume: {n} %', { n: Math.round(x * 100) }));
  }
  else if (k === 'm') toggleMute();
  else if (k === 'f') toggleFull();
  else if (k === 'p') togglePip();
  else if (k === 'c') toggleSubs();
  else if (k === 'y') toggleLyrics();
  else if (k === 'n') { if (hasNext.value) finish(); }
  else if (k === 'Home') seek(0);
  else if (k === 'End') seek(duration.value - 15);
  else if (k === '?') showKeys.value = !showKeys.value;
  else if (k === '<' || k === '>') { const n = SPEEDS.indexOf(speed.value) + (k === '>' ? 1 : -1); setSpeed(SPEEDS[Math.max(0, Math.min(SPEEDS.length - 1, n))], true); }
  else if (/^[0-9]$/.test(k) && duration.value) seek(duration.value * Number(k) / 10);
  else return;
  e.preventDefault(); wake();
}
const onFull = () => { full.value = !!document.fullscreenElement; };

onMounted(async () => {
  initCast();
  const v = video.value!;
  try { v.volume = Math.min(1, Math.max(0, Number(localStorage.getItem('volume') || 1))); v.muted = localStorage.getItem('muted') === '1'; } catch { /* none */ }
  v.addEventListener('timeupdate', () => { if (cast.on) return; now.value = base.value + offset.value + v.currentTime; });
  v.addEventListener('progress', () => { buffered.value = v.buffered.length ? v.buffered.end(v.buffered.length - 1) : 0; });
  v.addEventListener('play', () => { if (cast.on) return; paused.value = false; wake(); if (sound) sound.ctx.resume().catch(() => {}); });
  // The browser's own menu (picture-in-picture …) can change the speed too: keep it in step.
  v.addEventListener('ratechange', () => { if (SPEEDS.includes(v.playbackRate) && v.playbackRate !== speed.value) setSpeed(v.playbackRate); });
  // (Not when the player is left: that pause comes after "stopped", and the server would take the playback up again.)
  v.addEventListener('pause', () => { if (cast.on) return; paused.value = true; idle.value = false; if (!v.ended && !gone) report('paused'); });
  v.addEventListener('waiting', () => { waiting.value = true; });
  v.addEventListener('playing', () => { waiting.value = false; });
  v.addEventListener('canplay', () => { waiting.value = false; });
  v.addEventListener('volumechange', () => {
    if (cast.on) return;
    muted.value = v.muted; volume.value = v.volume;
    try { localStorage.setItem('muted', v.muted ? '1' : '0'); } catch { /* none */ }
  });
  v.addEventListener('ended', ended);
  // The small window closed while only it showed: ✕ (the browser pauses the video just after) ends playing,
  // "back to tab" brings the big player back.
  v.addEventListener('leavepictureinpicture', () => {
    if (!playing.small) return;
    window.setTimeout(() => {
      if (gone || !playing.small) return;
      if (v.paused) { playing.id = ''; playing.small = false; } else router.push({ name: 'play', params: { id: props.id } });
    }, 300);
  });
  v.addEventListener('error', () => { if (v.src) { waiting.value = false; error.value = t('This video could not be played. Try a lower quality in ⚙.'); } });
  document.addEventListener('keydown', key);
  document.addEventListener('fullscreenchange', onFull);
  for (const ev of INPUT) document.addEventListener(ev, someone, { passive: true, capture: true });
  for (const ev of INPUT) document.addEventListener(ev, sleepWake, { passive: true, capture: true });
  sleepTimer = window.setInterval(sleepCheck, 1000);
  try {
    it.value = list<Item>(await get('/library/metadata/' + props.id))[0] || null;
    if (!it.value) { error.value = t('Not found'); return; }
    chooseTracks();
    loadLyrics(it.value); mediaSession(it.value);
    if (it.value.type === 'movie' && !(Number(route.query.t) > 0) && !tg.code && !cast.on && !catchUp && !onChannel) { waiting.value = false; await playPrerolls(); waiting.value = true; }
    // (Left during the break: nothing of this title was played, nothing to report.)
    if (breakLeft.value !== null) { waiting.value = false; done = true; await waitForAir(); done = gone; waiting.value = true; }
    if (gone) return;
    await load(Number(route.query.t) || 0);
    if (route.query.paused) { if (cast.on) castPause(); else v.pause(); }
    // The next title while only the small window showed: into the small window too. The browser may refuse
    // that without a click; then the big player comes back with it.
    if (playing.small && !gone) {
      const toSmall = () => { v.requestPictureInPicture().catch(() => { if (!gone && playing.small) router.push({ name: 'play', params: { id: props.id } }); }); };
      if (v.readyState >= 1) toSmall(); else v.addEventListener('loadedmetadata', toSmall, { once: true });
    }
    if (tg.code) {
      // In a room: a title started here (the next episode …) goes to the others; one from the room was said already.
      if (!route.query.together) { tg.quiet = 0; tgSend(Number(route.query.t) || 0, false, { item: it.value.id }); }
      else if (route.query.joined) say(others.value.length ? t('Joined — watching with {names}', { names: others.value.join(', ') }) : t('Waiting for the others — playing starts for everyone when you press play'));
      tgTimer = window.setInterval(tgPoll, 2000);
    }
    const id = it.value.id;
    if (media.value) get<Container<'Chapter', { start: number, title: string }>>(`/library/metadata/${id}/chapters`).then(r => {
      chapters.value = (r.MediaContainer.Chapter || []).map(c => ({ at: c.start / 1000, title: chapterName(c.title) }));
    }).catch(() => {});
    if (!route.query.queue && !catchUp && !onChannel) nextEpisode().then(n => { upNext.value = n; }).catch(() => {});
    timer = window.setInterval(() => { if (!paused.value) report('playing'); }, 10000);
  } catch (e) { error.value = (e as Error).message; waiting.value = false; }
});
onBeforeUnmount(() => {
  gone = true; preEnd(false); breakOver();
  clearInterval(timer); clearTimeout(idleTimer); clearTimeout(noticeTimer); clearTimeout(freshTimer); clearInterval(countdown); clearTimeout(stillTimer);
  for (const ev of INPUT) document.removeEventListener(ev, someone, { capture: true });
  for (const ev of INPUT) document.removeEventListener(ev, sleepWake, { capture: true });
  clearInterval(sleepTimer); sleepFade(1); clearInterval(tgTimer);
  // Leaving the player (not going on to the next episode) ends the sleep timer.
  // (the TV too; going on to the next episode, it plays that one)
  if (!playing.id) { watching.sleep = null; castStop(); tgLeave(); }
  if (castHooks.started === castStarted) { castHooks.started = castHooks.ended = castHooks.finished = castHooks.failed = undefined; }
  if (sound) sound.ctx.close().catch(() => {});
  document.removeEventListener('keydown', key);
  document.removeEventListener('fullscreenchange', onFull);
  if ('mediaSession' in navigator) navigator.mediaSession.metadata = null;
  if (it.value && !stopped.value && !done) report('stopped');
  const v = video.value;
  if (v && document.pictureInPictureElement === v) document.exitPictureInPicture().catch(() => {});
  if (v) { v.pause(); v.removeAttribute('src'); v.load(); }
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
});

// While the seek bar is pressed it shows where the pointer is (the seek waiting to happen), else the video.
const pending = ref<number | null>(null);
const pct = computed(() => (duration.value ? Math.min(100, ((pending.value ?? now.value) / duration.value) * 100) : 0));
const bufPct = computed(() => (duration.value ? Math.min(100, ((base.value + offset.value + buffered.value) / duration.value) * 100) : 0));
// The lines move with the controls.
const bottom = ref<HTMLElement | null>(null);
watch(idle, () => placeCues());
const methodName = computed(() => method.value === 'transcode' ? t('converting') : ''); // only converting is worth a word; direct and repackaged are the usual case
// A click on the time switches to the time left (kept with the account). The top says when it ends, also while
// paused (the end moves on with the clock, as in Plex), and shows the time of day at the right.
const timeLeft = computed(() => pref('timeLeft', '0') === '1');
const timeText = computed(() => (timeLeft.value && duration.value ? '−' + fmtTime(duration.value - now.value) : `${fmtTime(now.value)} / ${fmtTime(duration.value)}`));
const endsAt = computed(() => {
  void sleepTick.value; // follows the clock while paused
  if (!duration.value) return '';
  return t('ends at {time}', { time: fmtClock(new Date(Date.now() + ((duration.value - now.value) / (speed.value || 1)) * 1000)) });
});
const clock = computed(() => { void sleepTick.value; return fmtClock(new Date()); });
</script>

<template>
  <div ref="box" class="player" :class="{ idle, small: playing.small }" :style="cueStyle" @mousemove="wake" @click.self="toggle">
    <video ref="video" playsinline :poster="cover" @click="toggle"></video>
    <div v-if="lyrics && lyricsOn" ref="lyricsBox" class="p-lyrics" :class="{ sync: lyrics.synced }" @click.self="toggle">
      <p v-for="(x, n) in lyrics.lines" :key="n" :class="{ now: n === lyricLine }" @click="lyrics.synced && x.t !== undefined && seek(x.t / 1000)">{{ x.text || ' ' }}</p>
    </div>
    <div v-if="pre" class="p-preroll">
      <video ref="preVideo" :key="pre.url" :src="pre.url" playsinline @ended="preEnd(true)" @error="preEnd(true)"></video>
      <button v-if="pre.several" class="p-pre-next" @click.stop="preEnd(true)">{{ t('Next video') }}</button>
      <button class="primary p-pre-skip" @click.stop="preEnd(false)">{{ pre.several ? t('Skip all') : t('Skip') }}</button>
    </div>
    <div v-if="breakLeft !== null && it" class="p-break" :style="{ backgroundImage: `url('${picture(`/library/metadata/${it.type === 'episode' ? it.grandparentRatingKey : it.id}/art?v=${it.updatedAt || 0}`)}')` }" @click.stop>
      <h2>{{ t('Break') }}</h2>
      <div class="left" role="timer">{{ fmtTime(breakLeft) }}</div>
      <div>{{ t('Going on at {time} with', { time: fmtClock(new Date(airAt)) }) }}</div>
      <div class="what">{{ title }}</div>
      <button @click="close">{{ t('Close') }}</button>
    </div>
    <div v-if="cast.on" class="p-cast" @click="toggle"><Icon name="cast" /><div>{{ t('Playing on {device}', { device: cast.device }) }}</div></div>
    <div v-if="waiting && !error" class="spinner" aria-hidden="true"></div>
    <div v-if="error || stopped" class="p-msg">
      <h2>{{ stopped ? (stoppedScreen ? t('Time is up') : t('Playback stopped')) : error }}</h2>
      <p v-if="stopped">{{ stoppedMsg || t('The owner of this server stopped your playback.') }}</p>
      <button class="primary" @click="close">{{ t('Back') }}</button>
    </div>
    <div class="p-top">
      <button class="iconbtn" :title="t('Close (Esc)')" :aria-label="t('Close (Esc)')" @click="close"><Icon name="back" /></button>
      <div>
        <div class="p-title"><img v-if="titleLogo" :src="titleLogo" :alt="title" :title="title" @load="logoSize" @error="logoBroken = true"><template v-else>{{ title }}</template></div>
        <div class="dim">{{ subLine }}<span v-if="it && methodName"> · {{ methodName }}</span><span v-if="cast.on"> · {{ t('on {device}', { device: cast.device }) }}</span><span v-if="tg.code"> · {{ others.length ? t('together with {names}', { names: others.join(', ') }) : t('together (waiting for others)') }} · <a href="#" @click.prevent="inviting = true">{{ t('Invite more') }}</a></span><span v-if="endsAt"> · {{ endsAt }}</span><span v-if="sleepLine"> · {{ sleepLine }}</span></div>
      </div>
      <div class="p-clock" aria-hidden="true">{{ clock }}</div>
    </div>
    <div v-if="notice" class="p-notice">{{ notice }}</div>
    <Modal v-if="inviting && tg.code" :title="t('Watch together')" @close="inviting = false" @click.stop>
      <h3>{{ t('People here') }}</h3>
      <TogetherPeople :code="tg.code" />
      <RoomGuests v-if="session.me?.guest_rooms" :code="tg.code" />
      <template #actions><button @click="inviting = false">{{ t('Close') }}</button></template>
    </Modal>
    <div v-if="showKeys" class="p-keys" @click.stop>
      <h2>{{ t('Keyboard shortcuts') }}</h2>
      <table>
        <tbody><tr v-for="[k, what] in KEYS" :key="k">
          <td><template v-for="(p, n) in keyParts(k)" :key="n"><kbd v-if="p.kbd">{{ p.x }}</kbd><template v-else>{{ ' ' + p.x + ' ' }}</template></template></td>
          <td>{{ t(what) }}</td>
        </tr></tbody>
      </table>
      <div class="actions"><button @click="showKeys = false">{{ t('Close') }}</button></div>
    </div>
    <div v-if="nextBox" class="p-next" @click.stop>
      <img :src="picture(nextBox.item.thumb || `/library/metadata/${nextBox.item.id}/thumb`, 300)" alt="">
      <div>
        <template v-if="nextBox.still">
          <b>{{ t('Are you still watching?') }}</b>
          <div class="dim">{{ nextName(nextBox.item) }} · {{ t('stops in {n} s', { n: nextBox.left ?? 0 }) }}</div>
        </template>
        <template v-else>
          <div class="dim">{{ t('Up next') }}<template v-if="nextBox.left !== null"> · {{ t('in {n} s', { n: nextBox.left }) }}</template></div>
          <b>{{ nextBox.item.type === 'episode' ? nextBox.item.grandparentTitle : nextBox.item.title }}</b>
          <div v-if="nextBox.item.type === 'episode'">{{ nextName(nextBox.item) }}</div>
        </template>
        <div class="actions">
          <button class="primary" @click="playNext">{{ nextBox.still ? t('Yes, keep watching') : t('Play now') }}</button>
          <button @click="nextBox.still ? (hideNext(), close()) : cancelNext()">{{ nextBox.still ? t('Stop') : t('Cancel') }}</button>
        </div>
      </div>
    </div>
    <button v-if="skipBtn && !nextBox && !error && !stopped" class="p-skip" :class="{ shown: skipFresh || !idle }" @click.stop="doSkip">{{ skipBtn.label }}</button>
    <div ref="bottom" class="p-bottom" @click.stop>
      <div class="seek" :class="{ drag: pending !== null }" role="slider" :aria-label="t('Position')" aria-valuemin="0" :aria-valuemax="Math.round(duration)"
        :aria-valuenow="Math.round(pending ?? now)" :aria-valuetext="fmtTime(pending ?? now)"
        @pointerdown="barDown" @pointermove="barMove" @pointerup="barUp" @pointercancel="barCancel" @pointerleave="unhover">
        <div class="rail"></div>
        <div class="buf" :style="{ width: bufPct + '%' }"></div>
        <div class="fill" :style="{ width: pct + '%' }"></div>
        <div class="marks">
          <div v-for="c in chapters.length > 1 ? chapters.slice(1) : []" :key="'c' + c.at" class="mark chap" :style="{ left: at(c.at) + '%' }"></div>
          <div v-for="c in credits" :key="'e' + c" class="mark" :style="{ left: at(c) + '%' }"></div>
          <template v-for="m in [intro, recap]" :key="m ? 'i' + m[0] : ''"><div v-if="m" class="mark span" :style="{ left: at(m[0]) + '%', width: Math.max(0.3, at(m[1]) - at(m[0])) + '%' }"></div></template>
        </div>
        <div class="knob" :style="{ left: pct + '%' }"></div>
        <div v-if="tip" class="seek-tip" :style="{ left: tip.x + 'px' }"><img v-if="still" :src="still" alt=""><span>{{ tip.text }}</span></div>
      </div>
      <div class="p-controls">
        <button class="iconbtn" :aria-label="paused ? t('Play') : t('Pause')" @click="toggle"><Icon :name="paused ? 'play' : 'pause'" /></button>
        <button class="iconbtn" :title="t('Back 10 seconds (←)')" :aria-label="t('Back 10 seconds (←)')" @click="skip(-10)"><Icon name="rew" /></button>
        <button class="iconbtn" :title="t('Forward 30 seconds (→)')" :aria-label="t('Forward 30 seconds (→)')" @click="skip(30)"><Icon name="fwd" /></button>
        <button v-if="hasNext" class="iconbtn" :title="t('Next (N)')" :aria-label="t('Next (N)')" @click="finish()"><Icon name="next" /></button>
        <button class="iconbtn" :aria-label="muted ? t('Sound on') : t('Mute')" @click="toggleMute"><Icon :name="muted || volume === 0 ? 'mute' : 'vol'" /></button>
        <input class="vol" type="range" min="0" max="1" step="0.05" :value="muted ? 0 : volume" :aria-label="t('Volume')" @input="setVolume(Number(($event.target as HTMLInputElement).value))">
        <button class="time" :title="t('Click: show time left')" @click="savePref('timeLeft', timeLeft ? '0' : '1').catch(() => {})">{{ timeText }}</button>
        <span class="grow"></span>
        <div v-if="chapters.length > 1" class="p-menu-wrap">
          <button class="iconbtn label" :class="{ on: menu === 'chapters' }" @click="menu = menu === 'chapters' ? '' : 'chapters'">{{ t('Chapters') }}</button>
          <div v-if="menu === 'chapters'" class="p-menu">
            <button v-for="c in chapters" :key="c.at" :class="{ on: chapterAt(now) === c }" @click="menu = ''; seek(c.at)">{{ c.title }} <span class="dim">· {{ fmtTime(c.at) }}</span></button>
          </div>
        </div>
        <div class="p-menu-wrap">
          <button v-if="audios.length > 1" class="iconbtn label" :class="{ on: menu === 'audio' }" @click="menu = menu === 'audio' ? '' : 'audio'">{{ t('Audio') }}</button>
          <div v-if="menu === 'audio'" class="p-menu">
            <button :class="{ on: audio === null }" @click="setAudio(null)">{{ t('Default audio') }}</button>
            <button v-for="(a, i) in audios" :key="i" :class="{ on: audio !== null && a.index === audio }" @click="setAudio(a)">{{ audioName(a) }}</button>
          </div>
        </div>
        <div class="p-menu-wrap">
          <button v-if="lyrics" class="iconbtn" :class="{ on: lyricsOn }" :title="t('Lyrics (Y)')" :aria-label="t('Lyrics (Y)')" @click="toggleLyrics"><Icon name="lyrics" /></button>
          <button v-if="subs.length" class="iconbtn" :class="{ on: sub >= 0 || burn !== null || menu === 'subs' }" :title="t('Subtitles (C)')" :aria-label="t('Subtitles (C)')" @click="menu = menu === 'subs' ? '' : 'subs'"><Icon name="cc" /></button>
          <div v-if="menu === 'subs'" class="p-menu">
            <button :class="{ on: sub < 0 && burn === null }" @click="setSub(-1)">{{ t('Off') }}</button>
            <button v-for="(s, i) in subs" :key="i" :class="{ on: sub === i || burn === i }" :disabled="part > 0 && !isPicture(s)" @click="setSub(i)">
              {{ subName(s, i) }}<template v-if="isPicture(s)"> · {{ t('burned in') }}</template>
            </button>
            <hr>
            <div class="p-menu-head">{{ t('Subtitle size') }}</div>
            <button v-for="[v, l] in SUB_SIZES" :key="v" :class="{ on: pref('subSize', '100') === v }" @click="setSubSize(v)">{{ t(l) }}</button>
            <template v-if="canTime">
              <hr>
              <div class="p-menu-head">{{ t('Subtitle timing') }}<template v-if="subs[sub].offsetMs"> · {{ fmtNum((subs[sub].offsetMs || 0) / 1000, 1) }} s</template></div>
              <button @click="syncSub">{{ t('Synchronize with the sound') }}</button>
              <button @click="nudgeSub(-500)">{{ t('Earlier by 0.5 s') }}</button>
              <button @click="nudgeSub(500)">{{ t('Later by 0.5 s') }}</button>
              <button v-if="subs[sub].offsetMs" @click="nudgeSub(null)">{{ t('Reset timing') }}</button>
            </template>
          </div>
        </div>
        <div class="p-menu-wrap">
          <button class="iconbtn" :class="{ on: menu === 'settings' }" :aria-label="t('Settings')" @click="page = 'main'; menu = menu === 'settings' ? '' : 'settings'"><Icon name="settings" /></button>
          <div v-if="menu === 'settings' && page === 'main'" class="p-menu">
            <button class="entry" @click="page = 'quality'">{{ t('Quality') }} <span class="dim">{{ qualityName(quality) }} ›</span></button>
            <button class="entry" @click="page = 'speed'">{{ t('Playback speed') }} <span class="dim">{{ speedName(speed) }} ›</span></button>
            <hr>
            <button v-if="hasNext" :class="{ on: autoNext }" @click="savePref('autoNext', autoNext ? '0' : '1').catch(() => {})">{{ autoNext ? '✓ ' : '' }}{{ t('Play the next episode by itself') }}</button>
            <button :class="{ on: night }" @click="setNight(!night)">{{ night ? '✓ ' : '' }}{{ t('Night mode') }}</button>
            <hr>
            <button class="entry" @click="page = 'sleep'">{{ t('Sleep timer') }} <span class="dim">{{ sleepLabel }} ›</span></button>
            <button class="entry" @click="menu = ''; showKeys = true">{{ t('Keyboard shortcuts') }} <span class="dim">?</span></button>
          </div>
          <div v-else-if="menu === 'settings' && page === 'sleep'" class="p-menu">
            <button class="p-menu-head back" @click="page = 'main'">‹ {{ t('Sleep timer') }}</button>
            <button :class="{ on: !sleep }" @click="setSleep(null)">{{ t('Off') }}</button>
            <button :class="{ on: !!sleep?.end }" @click="setSleep('end')">{{ it?.type === 'episode' ? t('End of this episode') : t('End of this movie') }}</button>
            <button v-for="n in SLEEP_MINUTES" :key="n" @click="setSleep(n)">{{ t('{n} minutes', { n }) }}</button>
          </div>
          <div v-else-if="menu === 'settings' && page === 'quality'" class="p-menu">
            <button class="p-menu-head back" @click="page = 'main'">‹ {{ t('Quality') }}</button>
            <button v-for="[v] in QUALITIES" :key="v" :class="{ on: quality === v }" @click="setQuality(v)">{{ qualityName(v) }}</button>
          </div>
          <div v-else-if="menu === 'settings'" class="p-menu">
            <button class="p-menu-head back" @click="page = 'main'">‹ {{ t('Playback speed') }}</button>
            <button v-for="x in SPEEDS" :key="x" :class="{ on: speed === x }" @click="menu = ''; setSpeed(x)">{{ speedName(x) }}</button>
          </div>
        </div>
        <button v-if="cast.available" class="iconbtn" :class="{ on: cast.on }" :title="t('Play on a TV (Chromecast)')" :aria-label="t('Play on a TV (Chromecast)')" @click="castPick"><Icon name="cast" /></button>
        <button v-if="pipOk" class="iconbtn" :title="t('Picture in picture (P)')" :aria-label="t('Picture in picture (P)')" @click="togglePip"><Icon name="pip" /></button>
        <button class="iconbtn" :title="full ? t('Leave full screen') : t('Full screen')" :aria-label="full ? t('Leave full screen') : t('Full screen')" @click="toggleFull"><Icon :name="full ? 'exitfull' : 'full'" /></button>
      </div>
    </div>
  </div>
</template>
