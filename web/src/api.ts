// Talking to the server's JSON API (GET /api/docs lists it). The sign-in is kept under the same keys as
// the usual web app's (localStorage / sessionStorage "token"), so both apps on one server share it.
import { reactive, ref } from 'vue';
import { t } from './i18n';

export interface Stream { kind: string, index?: number, codec?: string, language?: string, channels?: number, title?: string }
export interface Subtitle { key: string, language?: string, title?: string, forced?: boolean, sdh?: boolean, codec?: string, embedded?: boolean, file?: string, offsetMs?: number | null }
export interface Media {
  id?: number, height?: number, width?: number, size?: number, container?: string, videoCodec?: string, audioCodec?: string,
  audioChannels?: number, bitrate?: number, edition?: string, streams?: Stream[], subtitles?: Subtitle[], Part?: { duration?: number }[],
}
export interface Person { key?: string, name?: string, role?: string, thumb?: string, photo?: string, /** In how many titles of the library. */ count?: number }
export interface Item {
  id: number, type: string, title: string, ratingKey?: string, year?: number, thumb?: string, summary?: string, tagline?: string,
  duration?: number, viewOffset?: number, viewCount?: number, leafCount?: number, viewedLeafCount?: number, missingLeafCount?: number,
  index?: number, parentIndex?: number, parentTitle?: string, grandparentTitle?: string, parentRatingKey?: string,
  grandparentRatingKey?: string, grandparentThumb?: string, genres?: string[], contentRating?: string, rating?: number,
  studio?: string, editionTitle?: string, missing?: boolean, librarySectionID?: number, squareThumb?: string, clearLogo?: string, role?: string, favorite?: boolean, watchlist?: boolean, updatedAt?: number,
  /** An album: album, ep, single, live, compilation or soundtrack. */
  releaseType?: string,
  /** Scores by source ("imdb": 7.4, "metacritic": 67 …), the release day, your stars (0–10) and when it was added and last played (Unix seconds). */
  scores?: Record<string, number | string>, originallyAvailableAt?: string, userRating?: number, addedAt?: number, lastViewedAt?: number,
  credits?: number[], intro?: { start: number, end: number }, recap?: { start: number, end: number }, loudness?: number,
  /** One of several episodes in one file: the first one's id, and the first and last episode. */
  sharedFile?: { id: number, first: number, last: number },
  /** "What happened so far": the episode before, played from `from` to `to` (ms, its credits). */
  catchUp?: { id: number, from: number, to: number, parentIndex?: number, index?: number, title?: string },
  /** The sound and subtitles chosen for its movie or show (tracks.ts). */
  trackPick?: { audio: string, subtitle: string },
  Media?: Media[], extra?: { cast?: Person[], directors?: string[], writers?: string[], creators?: string[], original_title?: string, collections?: string[] },
}
export interface Playlist {
  id: number, title: string, summary?: string, kind: 'manual' | 'smart' | 'default', smart?: boolean, default?: boolean,
  leafCount: number, duration?: number, thumbs?: string[], owner?: string, shared?: boolean, pinned?: boolean, editable?: boolean,
  /** A smart playlist's rules. */
  query?: { match_all: boolean, rules: { field: string, op: string, value: unknown }[], sort: string, limit: number | null, sections: number[] },
}
/** A chapter of a movie or episode (GET /library/metadata/{id}/chapters); start and end in ms. */
export interface Chapter { index: number, title: string, start: number, end: number, thumb?: string }
/** A collection or category of a library (GET /library/sections/{id}/collections). */
export interface Group { title: string, thumb?: string, childCount: number, viewedLeafCount?: number, smart?: boolean, onHome?: boolean }
export interface Hub { hubIdentifier: string, title: string, Metadata?: Item[] }
export interface Section { id: number, key: string, title: string, type: string, count?: number, videoCount?: number }
export interface Me {
  id: number, username: string, display_name?: string, full_name?: string, email?: string, two_factor?: boolean, admin: boolean,
  prefs?: Record<string, string>, can_download?: boolean, can_delete?: boolean, can_clean_duplicates?: boolean, channels?: boolean, allow_transcode?: boolean,
  /** The bell (Settings → Server → Notifications). */
  notifications?: boolean,
  /** Movie night (Settings → Server). */
  movie_night?: boolean,
  /** May make guest links (an admin, where switched on). */
  guest_links?: boolean,
  /** May ask guests without an account into a "Watch together" room. */
  guest_rooms?: boolean,
  /** Kids mode: a simpler app (set by an admin). */
  kids?: boolean,
  /** The profile picture: an emoji, and the address of a picture of one's own (it wins). */
  avatar?: string, avatar_url?: string | null,
  /** The left menu as this person arranged it (nav.ts). */
  sidebar?: { order?: string[], hidden?: string[] },
}
export interface Status { name: string, version: string, build?: string, built_at?: number, setup_needed: boolean, mail?: boolean, lan_url?: string }
export type Container<K extends string, T> = { MediaContainer: { [k in K]?: T[] } & { totalSize?: number, size?: number } };

const keepSignedIn = () => { try { return localStorage.getItem('autoLogin') !== '0'; } catch { return true; } };
/** The token of a sign-in link (?token=…), which the server's self-test uses to look at the pages: taken only from
 *  a server on this very computer, so nobody can sign somebody in to another account with a link. */
export function linkToken(address: string) {
  const u = new URL(address);
  return ['127.0.0.1', 'localhost'].includes(u.hostname) ? u.searchParams.get('token') || '' : '';
}
function loadToken() { try { return sessionStorage.getItem('token') || localStorage.getItem('token') || ''; } catch { return ''; } }

/** Who is signed in and what they may see; filled by boot(). */
export const session = reactive({
  token: loadToken(),
  me: null as Me | null,
  status: null as Status | null,
  sections: [] as Section[],
});

export function saveToken(tok: string) {
  session.token = tok;
  try {
    if (keepSignedIn()) { localStorage.setItem('token', tok); sessionStorage.removeItem('token'); }
    else { sessionStorage.setItem('token', tok); localStorage.removeItem('token'); }
  } catch { /* private window: the sign-in lasts for this page */ }
}

export function forgetToken() {
  session.token = ''; session.me = null; session.sections = [];
  dropStart();
  tickets.clear(); pictureTicket.value = '';
  try { localStorage.removeItem('token'); sessionStorage.removeItem('token'); } catch { /* none */ }
}

{ const tok = linkToken(window.location.href); if (tok) { saveToken(tok); window.history.replaceState(null, '', '/' + window.location.hash); } }

export class ApiError extends Error {
  constructor(message: string, public status: number, public data: Record<string, unknown> | null) { super(message); }
}

/** Called when the server says the sign-in is no longer valid (set by main.ts: back to the sign-in page). */
export let onSignedOut = () => {};
export function setSignedOutHandler(f: () => void) { onSignedOut = f; }

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  if (method !== 'GET') asked.clear();
  const headers: Record<string, string> = { 'X-Token': session.token, Accept: 'application/json' };
  const opt: RequestInit = { method, headers };
  if (body !== undefined) { headers['Content-Type'] = 'application/json'; opt.body = JSON.stringify(body); }
  let r: Response;
  try { r = await fetch(path, opt); } catch {
    throw new ApiError(t('No connection to the server. Check the network and try again.'), 0, null);
  }
  let j: Record<string, unknown> | null = null;
  try { j = await r.json(); } catch { /* not JSON */ }
  if (r.status === 401 && session.token && !path.startsWith('/api/login')) {
    forgetToken(); onSignedOut();
    throw new ApiError(t('Please sign in again'), 401, j);
  }
  if (!r.ok) {
    const msg = j && typeof j.error === 'string' ? t(j.error) : t('The server answered with an error ({n}).', { n: r.status });
    throw new ApiError(msg, r.status, j);
  }
  return j as T;
}
export const get = <T = unknown>(path: string) => api<T>('GET', path);

// What a title's page asks for, asked for already when a poster is about to be opened; each answer is used once,
// for ten seconds at most, and not after a change.
const asked = new Map<string, { at: number, answer: Promise<unknown> }>();
const FRESH = 10_000;
export function askAhead(it: Item) {
  const paths = ['/library/metadata/' + it.id];
  if (['show', 'season', 'artist', 'album'].includes(it.type)) paths.push(`/library/metadata/${it.id}/children`);
  askPaths(paths);
}
function askPaths(paths: string[]) {
  for (const [p, a] of asked) if (Date.now() - a.at > FRESH) asked.delete(p);
  for (const p of paths) {
    if (asked.has(p)) continue;
    const answer = get(p);
    answer.catch(() => {});
    asked.set(p, { at: Date.now(), answer });
  }
}
/** GET, with the answer asked for ahead when there is one. */
export function getAhead<T = unknown>(path: string): Promise<T> {
  const a = asked.get(path);
  asked.delete(path);
  return a && Date.now() - a.at <= FRESH ? (a.answer as Promise<T>).catch(() => get<T>(path)) : get<T>(path);
}

/** The list in a MediaContainer answer (Metadata, Hub, Directory …). */
export function list<T>(j: unknown, key = 'Metadata'): T[] {
  const mc = j && typeof j === 'object' ? (j as { MediaContainer?: Record<string, unknown> }).MediaContainer : undefined;
  const v = mc && mc[key];
  return Array.isArray(v) ? (v as T[]) : [];
}

// ---------- tickets
// Picture, video and subtitle addresses carry a short-lived ticket (GET /api/ticket) instead of the sign-in
// token, which would otherwise end up in proxy logs and the browser history. '' = pictures, 'item=<id>' = one
// item's video and subtitles.
const tickets = new Map<string, { ticket: string, expires: number }>();
/** The picture ticket; pictures are drawn again when it is renewed. */
export const pictureTicket = ref('');

export async function ticket(q = ''): Promise<string> {
  const c = tickets.get(q);
  if (c && c.expires - Date.now() / 1000 > 600) return c.ticket;
  const r = await api<{ ticket: string, expires: number }>('GET', '/api/ticket' + (q ? '?' + q : ''));
  tickets.set(q, r);
  if (!q) pictureTicket.value = r.ticket;
  return r.ticket;
}
/** A new sign-in token (rotated): the tickets of the old one are asked for again. */
export function renewTickets() { tickets.clear(); ticket().catch(() => {}); }
setInterval(() => { if (session.me) ticket().catch(() => {}); }, 5 * 60 * 1000);
document.addEventListener('visibilitychange', () => { if (!document.hidden && session.me) ticket().catch(() => {}); });

export const withTicket = (p: string, tk: string) => p + (p.includes('?') ? '&' : '?') + 'ticket=' + encodeURIComponent(tk);
/** A picture address (scaled down on the server to about w px wide when given). */
export function picture(p: string | undefined | null, w?: number): string {
  if (!p) return '';
  if (/^https?:/.test(p)) return p;
  return withTicket(w ? p + (p.includes('?') ? '&' : '?') + 'w=' + w : p, pictureTicket.value);
}

// ---------- start
// What the last visit ended with, kept in this browser next to the sign-in it belongs to (and gone with it): who is
// signed in, the libraries, the picture ticket and home's rows. So the app opens with them at once, and what
// the server says now takes their place a moment later.
interface Start { token: string, me?: Me, status?: Status | null, sections?: Section[], ticket?: { ticket: string, expires: number }, home?: unknown }
const START = 'start';
let startKept: Start | null = null;
function readStart(): Start | null {
  if (startKept?.token === session.token) return startKept;
  startKept = null;
  try {
    const s = JSON.parse(sessionStorage.getItem(START) || localStorage.getItem(START) || 'null') as Start | null;
    if (s && session.token && s.token === session.token) startKept = s;
  } catch { /* storage blocked, or not readable: a start without it */ }
  return startKept;
}
function keepStart(part: Partial<Start>) {
  if (!session.token) return;
  startKept = { ...readStart(), token: session.token, ...part };
  // Where the sign-in is kept, too (only for this tab, or for good). Too big for the browser: not kept.
  try {
    const [to, not] = keepSignedIn() ? [localStorage, sessionStorage] : [sessionStorage, localStorage];
    not.removeItem(START);
    to.setItem(START, JSON.stringify(startKept));
  } catch { dropStart(); }
}
function dropStart() {
  startKept = null;
  try { localStorage.removeItem(START); sessionStorage.removeItem(START); } catch { /* none */ }
}
/** Home's rows as they were last shown to this person (HomeView.vue). */
export const keptHome = <T>() => readStart()?.home as T | undefined;
export const keepHome = (home: unknown) => keepStart({ home });

/** Opening the app: with what was kept, at once (the server's answers follow); the first time as boot(). */
export async function start() {
  const s = readStart();
  // Home's rows are asked for along with who is signed in, not after it.
  if (session.token && ['', '#', '#/'].includes(window.location.hash)) askPaths(['/hubs']);
  const fresh = boot();
  if (!s?.me || !s.sections || !s.ticket || s.ticket.expires - Date.now() / 1000 < 600) return fresh;
  fresh.catch(() => {});
  tickets.set('', s.ticket); pictureTicket.value = s.ticket.ticket;
  session.status = s.status || null; session.sections = s.sections; session.me = s.me;
}

/** Asks who is signed in and what they may see. Without a valid sign-in, session.me stays null. */
export async function boot() {
  const [status, me, secs] = await Promise.all([
    get<Status>('/api/status').catch(() => null),
    session.token ? get<Me>('/api/me').catch(() => null) : Promise.resolve(null),
    session.token ? get<Container<'Directory', Section>>('/library/sections').catch(() => null) : Promise.resolve(null),
  ]);
  session.status = status;
  if (me && secs) {
    await ticket().catch(() => {});
    session.me = me;
    session.sections = list<Section>(secs, 'Directory');
    keepStart({ me, status, sections: session.sections, ticket: tickets.get('') });
  }
}

export async function signIn(token: string) {
  saveToken(token);
  await boot();
}

export async function signOut() {
  try { await api('POST', '/api/logout'); } catch { /* signed out anyway */ }
  forgetToken();
}

/** Settings that follow the person from browser to browser (POST /api/me/prefs); they count here at once. */
export function savePref(key: string, value: string | null) {
  const me = session.me;
  if (!me) return Promise.resolve();
  const prefs = { ...(me.prefs || {}) };
  if (value === null) delete prefs[key]; else prefs[key] = value;
  me.prefs = prefs;
  return api('POST', '/api/me/prefs', { [key]: value }).then(() => {});
}
/** One of those settings, or def when it was never set. */
export const pref = (key: string, def = '') => (session.me && session.me.prefs && key in session.me.prefs ? session.me.prefs[key] : def);
