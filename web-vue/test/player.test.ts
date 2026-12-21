// The player (views/PlayerView.vue), with a made-up <video>: how a file plays (the server's decision, the
// quality of the account, where it starts), the keys, progress to the server, the end and the next episode; the
// pre-roll, skipping intro and credits, chapters and the seek bar, subtitles and their timing, audio, ⚙ (quality,
// speed, night mode, sleep timer), the list of keys, lyrics, "what happened so far", split movies, watching together.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { playing } from '../src/pip';
import { queue, upQueue, watching } from '../src/queue';
import { router } from '../src/router';
import PlayerView from '../src/views/PlayerView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const HEAT = { id: 7, type: 'movie', title: 'Heat', year: 1995, duration: 600_000, Media: [{ height: 1080, container: 'mkv', streams: [{ kind: 'audio', index: 1, language: 'de' }, { kind: 'audio', index: 2, language: 'en' }] }] };
const EP = { id: 32, type: 'episode', title: 'Pilot', index: 1, parentIndex: 1, grandparentTitle: 'Lost', grandparentRatingKey: '30', duration: 600_000, Media: [{ height: 720 }] };
const md = (it: unknown) => ({ MediaContainer: { Metadata: [it] } });
const BASE: Record<string, Answer> = {
  'GET /api/ticket': { ticket: 'tk', expires: 9e9 },
  'GET /api/preroll': { urls: [] },
  'GET /library/metadata/7': md(HEAT),
  'GET /library/metadata/32': md(EP),
  'GET /library/metadata/7/chapters': { MediaContainer: {} },
  'GET /library/metadata/32/chapters': { MediaContainer: {} },
  'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [EP, { id: 33, type: 'episode', title: 'Two', index: 2, parentIndex: 1, grandparentTitle: 'Lost' }] } },
  'GET /library/metadata/7/decision': { method: 'direct', allowed: true },
  'GET /library/metadata/32/decision': { method: 'direct', allowed: true },
  'POST /:/timeline': {},
  'GET /api/lyrics': {},
};
// A <video> that plays when asked: its own paused, play() and pause() with their events.
beforeEach(() => {
  const P = HTMLMediaElement.prototype as unknown as Record<string, unknown>;
  const state = new WeakMap<object, boolean>();
  Object.defineProperty(P, 'paused', { configurable: true, get() { return state.get(this) ?? true; } });
  Object.defineProperty(P, 'ended', { configurable: true, get() { return false; } });
  P.play = vi.fn(function (this: HTMLMediaElement) { state.set(this, false); this.dispatchEvent(new Event('play')); return Promise.resolve(); });
  P.pause = vi.fn(function (this: HTMLMediaElement) { if (state.get(this) === false) { state.set(this, true); this.dispatchEvent(new Event('pause')); } });
  P.load = vi.fn();
});
async function open(id: string, query: Record<string, string> = {}, routes: Record<string, Answer> = {}) {
  calls = fakeServer({ ...BASE, ...routes });
  await router.push({ name: 'play', params: { id }, query });
  w = mount(PlayerView, { props: { id, query }, global: { plugins: [router], stubs: { teleport: true, Icon: true, TogetherPeople: true } }, attachTo: document.body });
  await flushPromises();
  await flushPromises();
  return w;
}
const decision = () => calls.filter(c => c.path.includes('/decision')).map(c => decodeURIComponent(c.path.split('?')[1]));
const timeline = () => calls.filter(c => c.path.startsWith('/:/timeline')).map(c => new URL(c.path, 'http://x').searchParams).map(p => `${p.get('state')} ${p.get('time')}`);
const vid = (w: VueWrapper) => w.get('video').element as HTMLVideoElement;
const press = async (key: string, x: KeyboardEventInit = {}) => { document.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...x })); await flushPromises(); };

beforeEach(() => {
  setLang('en'); localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
  queue.items = []; watching.autoRun = 0; watching.sleep = null; playing.small = false; playing.id = '';
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML = ''; });

describe('how a file plays', () => {
  it('a movie from its start: the pre-roll videos asked for, then the file itself with its ticket', async () => {
    const w = await open('7');
    expect(calls.some(c => c.path === '/api/preroll')).toBe(true);
    expect(decision()[0]).toMatch(/^quality=original&offset=0\.000/);
    expect(vid(w).getAttribute('src')).toBe('/library/parts/7/file?ticket=tk');
    expect(w.text()).toContain('Heat');
  });

  it('resumed: no pre-roll; the decision from that place', async () => {
    await open('7', { t: '120' });
    expect(calls.some(c => c.path === '/api/preroll')).toBe(false);
    expect(decision()[0]).toMatch(/^quality=original&offset=120\.000/);
  });

  it("the account's quality; converted, the stream starts where it should", async () => {
    session.me = { ...(session.me as object), prefs: { quality: '720p-4' } } as never;
    const w = await open('7', { t: '120' }, { 'GET /library/metadata/7/decision': { method: 'transcode', allowed: true } });
    expect(decision()[0]).toMatch(/^quality=720p-4&offset=120\.000/);
    expect(vid(w).getAttribute('src')).toMatch(/^\/video\/transcode\/7\/stream\.mp4\?quality=720p-4&offset=120\.000.*&ticket=tk$/);
  });

  it('a file not bigger than the quality chosen plays as it is (unless the account says otherwise)', async () => {
    session.me = { ...(session.me as object), prefs: { quality: '720p-4' } } as never;
    let w = await open('32');
    expect(decision()[0]).toMatch(/^quality=original/);
    w.unmount();
    session.me = { ...(session.me as object), prefs: { quality: '720p-4', keepSmall: '0' } } as never;
    w = await open('32');
    expect(decision()[0]).toMatch(/^quality=720p-4/);
  });

  it('a repackaged stream starts at the key frame the server says', async () => {
    const w = await open('7', { t: '120' }, { 'GET /library/metadata/7/decision': { method: 'remux', allowed: true, start: 117.5 } });
    expect(vid(w).getAttribute('src')).toContain('offset=117.500');
  });

  it('direct play switched off: converted anyway; converting not allowed: said', async () => {
    session.me = { ...(session.me as object), prefs: { directPlay: '0' } } as never;
    let w = await open('7', { t: '1' });
    expect(vid(w).getAttribute('src')).toContain('&transcode=1');
    w.unmount();
    session.me = { ...(session.me as object), prefs: {} } as never;
    w = await open('7', { t: '1' }, { 'GET /library/metadata/7/decision': { method: 'direct', allowed: false } });
    expect(w.text()).toContain('Converting is switched off for your account');
  });

  it('not found; the server down', async () => {
    let w = await open('9', {}, { 'GET /library/metadata/9': { MediaContainer: { Metadata: [] } } });
    expect(w.text()).toContain('Not found');
    w.unmount();
    w = await open('7', {}, { 'GET /library/metadata/7': json({ error: 'Server error' }, 500) });
    expect(w.text()).toContain('Server error');
  });
});

describe('the keys and the progress', () => {
  it('a jump in a converted stream while the server is away: said, and no endless spinner', async () => {
    let down = false;
    const w = await open('7', { t: '100' }, { 'GET /library/metadata/7/decision': () => (down ? json({ error: 'The server is not reachable' }, 502) : { method: 'transcode', allowed: true }) });
    const v = vid(w);
    v.dispatchEvent(new Event('playing'));
    await flushPromises();
    down = true;
    await press('ArrowRight', { shiftKey: true });
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('The server is not reachable');
    expect(w.find('.spinner').exists()).toBe(false);
  });


  it('space pauses (saved there) and plays; arrows jump back 10 s and on 30 s; a number goes to its tenth', async () => {
    const w = await open('7', { t: '100' });
    const v = vid(w);
    v.dispatchEvent(new Event('loadedmetadata'));
    expect(v.currentTime).toBe(100);
    v.dispatchEvent(new Event('timeupdate'));
    await press(' ');
    expect(v.paused).toBe(true);
    await flushPromises();
    expect(timeline()).toEqual(['paused 100000']);
    await press(' ');
    expect(v.paused).toBe(false);
    await press('ArrowLeft');
    expect(v.currentTime).toBe(90);
    await press('ArrowRight');
    expect(v.currentTime).toBe(120);
    await press('5');
    expect(v.currentTime).toBe(300);
    await press('ArrowRight', { shiftKey: true });
    expect(v.currentTime).toBe(360);
  });

  it('the volume by the arrows, said and kept; m mutes', async () => {
    const w = await open('7', { t: '1' });
    const v = vid(w);
    v.volume = 0.5; v.dispatchEvent(new Event('volumechange'));
    await press('ArrowUp');
    expect(v.volume).toBe(0.55);
    expect(localStorage.getItem('volume')).toBe('0.55');
    expect(w.text()).toContain('Volume: 55 %');
    await press('m');
    expect(v.muted).toBe(true);
  });

  it('keys typed into a field are not the player\'s', async () => {
    const w = await open('7', { t: '100' });
    const v = vid(w);
    v.dispatchEvent(new Event('loadedmetadata'));
    const field = document.createElement('input');
    document.body.appendChild(field);
    field.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true }));
    expect(v.paused).toBe(false);
  });

  it('every 10 s while it plays, and when the player is left', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const w = await open('7', { t: '100' });
    const v = vid(w);
    v.currentTime = 130; v.dispatchEvent(new Event('timeupdate'));
    await vi.advanceTimersByTimeAsync(10000);
    expect(timeline()).toEqual(['playing 130000']);
    w.unmount();
    await flushPromises();
    // "stopped" is the last word: the pause of the video being taken down says nothing after it.
    expect(timeline()).toEqual(['playing 130000', 'stopped 130000']);
  });

  it('the owner stopped this playback: paused, and said', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const w = await open('7', { t: '100' }, { 'POST /:/timeline': { stopped: true, message: 'Time for bed' } });
    await vi.advanceTimersByTimeAsync(10000);
    await flushPromises();
    expect(vid(w).paused).toBe(true);
    expect(w.text()).toContain('Time for bed');
  });

  it('screen time: said when it runs out, and up stops the player in German too', async () => {
    setLang('de');
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    let left = 4;
    const w = await open('7', { t: '100' }, { 'POST /:/timeline': () => (left > 0 ? { ok: true, minutesLeft: left } : { ok: false, stopped: true, screenTime: true, message: "Today's screen time is used up. See you tomorrow!" }) });
    await vi.advanceTimersByTimeAsync(10000);
    await flushPromises();
    expect(w.text()).toContain('Heute noch 4 Minuten Bildschirmzeit');
    left = 0;
    await vi.advanceTimersByTimeAsync(10000);
    await flushPromises();
    expect(vid(w).paused).toBe(true);
    expect(w.text()).toContain('Die Zeit ist um');
    expect(w.text()).toContain('Die Bildschirmzeit für heute ist aufgebraucht. Bis morgen!');
  });
});

describe('the end', () => {
  it('an episode: watched to its end, then the next one after a countdown', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const w = await open('32', { t: '590' });
    const v = vid(w);
    v.currentTime = 599; v.dispatchEvent(new Event('timeupdate'));
    v.dispatchEvent(new Event('ended'));
    await flushPromises();
    expect(timeline()).toContain('stopped 600000');
    expect(w.get('.p-next').text()).toContain('Up next · in 10 s');
    expect(w.get('.p-next').text()).toContain('S1E2 · Two');
    await vi.advanceTimersByTimeAsync(10000);
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('33'));
    expect(watching.autoRun).toBe(1);
  });

  it('stopped long before its end (the connection dropped): the place is kept, not counted as watched', async () => {
    const w = await open('32', { t: '100' });
    const v = vid(w);
    v.currentTime = 100; v.dispatchEvent(new Event('timeupdate'));
    v.dispatchEvent(new Event('ended'));
    await flushPromises();
    expect(timeline()).toEqual(['paused 100000']);
    expect(w.text()).toContain('The video stopped before its end. Your place was saved.');
    expect(w.find('.p-next').exists()).toBe(false);
  });

  it('after a few in a row without anyone there it asks whether somebody is still watching', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    watching.autoRun = 3;
    const w = await open('32', { t: '590' });
    const v = vid(w);
    v.currentTime = 599; v.dispatchEvent(new Event('timeupdate'));
    v.dispatchEvent(new Event('ended'));
    await flushPromises();
    expect(w.get('.p-next').text()).toContain('stops in 30 s');
    expect(w.findAll('.p-next button').map(b => b.text())).toEqual(['Yes, keep watching', 'Stop']);
  });
});

describe('what the controls offer', () => {
  const btn = (w: VueWrapper, text: string) => w.findAll('button').find(b => b.text().trim() === text || b.attributes('aria-label') === text)!;
  const at = (w: VueWrapper, s: number) => { const v = vid(w); v.currentTime = s; v.dispatchEvent(new Event('timeupdate')); return flushPromises(); };
  const prefsSent = () => calls.filter(c => c.path === '/api/me/prefs').map(c => c.body);
  afterEach(async () => { const { tg } = await import('../src/together'); tg.code = ''; tg.members = []; tg.seq = 0; tg.quiet = 0; });

  it('the pre-roll videos one after the other, "Next video", "Skip all"; one alone only "Skip"', async () => {
    let w = await open('7', {}, { 'GET /api/preroll': { urls: ['/pre/a.mp4', '/pre/b.mp4', '/pre/c.mp4'] } });
    expect(w.get('.p-preroll video').attributes('src')).toBe('/pre/a.mp4');
    expect(decision()).toEqual([]);
    await btn(w, 'Next video').trigger('click');
    expect(w.get('.p-preroll video').attributes('src')).toBe('/pre/b.mp4');
    await w.get('.p-preroll video').trigger('ended');
    expect(w.get('.p-preroll video').attributes('src')).toBe('/pre/c.mp4');
    await btn(w, 'Skip all').trigger('click');
    await flushPromises();
    expect(w.find('.p-preroll').exists()).toBe(false);
    expect(decision()).toHaveLength(1);
    w.unmount();
    w = await open('7', {}, { 'GET /api/preroll': { urls: ['/pre/a.mp4'] } });
    expect(w.findAll('.p-preroll button').map(b => b.text())).toEqual(['Skip']);
  });

  it('"Skip intro" while it runs; at the credits "Next episode ▸", which counts as watched to the end', async () => {
    const w = await open('32', { t: '1' }, { 'GET /library/metadata/32': md({ ...EP, intro: { start: 10000, end: 60000 }, recap: { start: 0, end: 8000 }, credits: [570000] }) });
    expect(w.findAll('.marks .mark')).toHaveLength(3);
    await at(w, 3);
    expect(w.get('.p-skip').text()).toBe('Skip recap');
    await at(w, 20);
    expect(w.get('.p-skip').text()).toBe('Skip intro');
    await w.get('.p-skip').trigger('click');
    expect(vid(w).currentTime).toBe(60);
    await at(w, 100);
    expect(w.find('.p-skip').exists()).toBe(false);
    await at(w, 575);
    expect(w.get('.p-skip').text()).toBe('Next episode ▸');
    await w.get('.p-skip').trigger('click');
    await flushPromises();
    expect(timeline()).toContain('stopped 600000');
    expect(w.get('.p-next').text()).toContain('S1E2 · Two');
    // Cancelled: the box goes, the player stays.
    await btn(w, 'Cancel').trigger('click');
    expect(w.find('.p-next').exists()).toBe(false);
  });

  it('the chapters: marked on the bar, listed, one chosen; the bar shows the time and chapter under the pointer and seeks where it is let go', async () => {
    const w = await open('7', { t: '1' }, { 'GET /library/metadata/7/chapters': { MediaContainer: { Chapter: [{ start: 0, title: 'Chapter 1' }, { start: 300000, title: 'Bank' }] } } });
    expect(w.findAll('.mark.chap')).toHaveLength(1);
    await btn(w, 'Chapters').trigger('click');
    expect(w.findAll('.p-menu button').map(b => b.text())).toEqual(['Chapter 1 · 0:00', 'Bank · 5:00']);
    await w.findAll('.p-menu button')[1].trigger('click');
    expect(vid(w).currentTime).toBe(300);
    expect(w.find('.p-menu').exists()).toBe(false);
    const bar = w.get('.seek');
    const el = bar.element as HTMLElement & { setPointerCapture: (id: number) => void };
    el.getBoundingClientRect = () => ({ left: 0, width: 600, top: 0, height: 10, right: 600, bottom: 10, x: 0, y: 0, toJSON: () => ({}) });
    el.setPointerCapture = () => {};
    await bar.trigger('pointermove', { clientX: 450 });
    expect(w.get('.seek-tip').text()).toBe('7:30 · Bank');
    await bar.trigger('pointerdown', { clientX: 120, button: 0, pointerId: 1 });
    await bar.trigger('pointermove', { clientX: 150, pointerId: 1 });
    expect(bar.attributes('aria-valuenow')).toBe('150');
    expect(vid(w).currentTime).toBe(300);
    await bar.trigger('pointerup', { clientX: 150, pointerId: 1 });
    expect(vid(w).currentTime).toBe(150);
    await bar.trigger('pointerleave');
    expect(w.find('.seek-tip').exists()).toBe(false);
  });

  it('subtitles: a text one as a track, a picture one burned in by a new stream, C switches them off and on again', async () => {
    const subs = [{ key: '/library/streams/5', language: 'de', codec: 'srt' }, { key: '/library/streams/6', language: 'en', codec: 'hdmv_pgs_subtitle', embedded: true }];
    const w = await open('7', { t: '1' }, { 'GET /library/metadata/7': md({ ...HEAT, Media: [{ ...HEAT.Media[0], subtitles: subs }] }) });
    const v = vid(w);
    expect(v.querySelectorAll('track')).toHaveLength(1);
    await btn(w, 'Subtitles (C)').trigger('click');
    const items = w.findAll('.p-menu button').map(b => b.text());
    expect(items.slice(0, 3)).toEqual(['Off', 'German', 'English · burned in']);
    await w.findAll('.p-menu button')[2].trigger('click');
    await flushPromises();
    expect(decision().at(-1)).toContain('&subtitle=1');
    await press('c');
    expect(w.get('.p-notice').text()).toBe('Subtitles off');
    expect(decision().at(-1)).not.toContain('subtitle=');
    await press('c');
    expect(w.get('.p-notice').text()).toBe('Subtitles: English');
    expect(decision().at(-1)).toContain('&subtitle=1');
    // Not allowed to burn in: said, and none.
    session.me!.prefs = { burnSubs: 'never' };
    await btn(w, 'Subtitles (C)').trigger('click');
    await w.findAll('.p-menu button')[2].trigger('click');
    expect(w.get('.p-notice').text()).toContain('made of pictures');
  });

  it('a video without subtitles says so at C', async () => {
    const w = await open('7', { t: '1' });
    await press('c');
    expect(w.get('.p-notice').text()).toBe('No subtitles for this video');
  });

  it("the owner moves a subtitle's timing: by the sound, half a second either way, back to none", async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    const subs = [{ key: '/library/streams/5', language: 'de', codec: 'srt' }];
    const w = await open('7', { t: '1' }, {
      'GET /library/metadata/7': md({ ...HEAT, Media: [{ ...HEAT.Media[0], subtitles: subs }] }),
      'POST /library/streams/5/sync': { applied: true, offsetMs: 1500, scale: 1.001 },
      'PUT /library/streams/5/timing': (c: Call) => ((c.body as { reset?: boolean }).reset ? {} : { offsetMs: 2000 }),
    });
    await btn(w, 'Subtitles (C)').trigger('click');
    await w.findAll('.p-menu button')[1].trigger('click');
    await btn(w, 'Subtitles (C)').trigger('click');
    await btn(w, 'Synchronize with the sound').trigger('click');
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('Subtitles moved by 1.5 s · and stretched for another frame rate');
    await btn(w, 'Subtitles (C)').trigger('click');
    expect(w.get('.p-menu-head:last-of-type').text()).toBe('Subtitle timing · 1.5 s');
    await btn(w, 'Later by 0.5 s').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PUT' && c.path.endsWith('/timing'))?.body).toEqual({ delta_ms: 500 });
    expect(w.get('.p-notice').text()).toBe('Subtitles moved by 2.0 s');
    await btn(w, 'Reset timing').trigger('click');
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('Subtitle timing reset');
    // The track is fetched anew with the new timing.
    expect(vid(w).querySelector('track')!.getAttribute('src')).toContain('?r=');
  });

  it('another audio track: a repackaged stream with it, kept for the title', async () => {
    const w = await open('7', { t: '1' });
    await btn(w, 'Audio').trigger('click');
    expect(w.findAll('.p-menu button').map(b => b.text())).toEqual(['Default audio', 'German', 'English']);
    expect(w.get('.p-menu button.on').text()).toBe('Default audio');
    await w.findAll('.p-menu button')[2].trigger('click');
    await flushPromises();
    expect(decision().at(-1)).toContain('&audio=2');
    expect(vid(w).getAttribute('src')).toContain('/video/transcode/7/stream.mp4?quality=original');
    expect(vid(w).getAttribute('src')).toContain('&audio=2');
    expect(calls.find(c => c.path === '/api/items/7/tracks')?.body).toEqual({ audio: 'en' });
    // "Default audio": the file as it is again, and nothing kept for the title.
    const kept = calls.filter(c => c.path === '/api/items/7/tracks').length;
    await btn(w, 'Audio').trigger('click');
    expect(w.get('.p-menu button.on').text()).toBe('English');
    await w.findAll('.p-menu button')[0].trigger('click');
    await flushPromises();
    expect(decision().at(-1)).not.toContain('&audio=');
    expect(calls.filter(c => c.path === '/api/items/7/tracks').length).toBe(kept);
  });

  it('⚙: quality and speed kept with the account, night mode where the browser has none, the time left', async () => {
    const w = await open('7', { t: '100' });
    const v = vid(w);
    await at(w, 100);
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Quality Original quality ›').trigger('click');
    await btn(w, '720p 4 Mbps').trigger('click');
    await flushPromises();
    expect(prefsSent()).toEqual([{ quality: '720p-4' }]);
    expect(decision().at(-1)).toMatch(/^quality=720p-4&offset=100\.000/);
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Playback speed Normal speed ›').trigger('click');
    await btn(w, '1.5×').trigger('click');
    expect(v.playbackRate).toBe(1.5);
    await press('>');
    expect([v.playbackRate, w.get('.p-notice').text()]).toEqual([1.75, 'Speed: 1.75×']);
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Night mode').trigger('click');
    expect(w.get('.p-notice').text()).toBe('Night mode does not work in this browser.');
    await w.get('button.time').trigger('click');
    await flushPromises();
    expect(w.get('button.time').text()).toBe('−8:20');
    expect(prefsSent().at(-1)).toEqual({ timeLeft: '1' });
  });

  it('the sleep timer: the sound fades out and it pauses after the minutes chosen', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'setTimeout', 'clearTimeout', 'Date'] });
    const w = await open('7', { t: '100' });
    const v = vid(w);
    v.volume = 0.8;
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Sleep timer Off ›').trigger('click');
    await btn(w, '15 minutes').trigger('click');
    expect(w.get('.p-notice').text()).toBe('Sleep timer: 15 min left');
    await vi.advanceTimersByTimeAsync(14 * 60_000 + 50_000);
    expect(v.volume).toBeLessThan(0.8);
    expect(w.get('.p-top .dim').text()).toContain('sleep timer 0:10');
    await vi.advanceTimersByTimeAsync(11_000);
    expect(v.paused).toBe(true);
    expect(v.volume).toBe(0.8);
    expect(w.get('.p-notice').text()).toBe('Sleep timer: paused. Good night!');
    expect(watching.sleep).toBe(null);
  });

  it('the sleep timer at the end of the title stops at its credits', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const w = await open('7', { t: '100' }, { 'GET /library/metadata/7': md({ ...HEAT, credits: [550000] }) });
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Sleep timer Off ›').trigger('click');
    await btn(w, 'End of this movie').trigger('click');
    expect(w.get('.p-top .dim').text()).toContain('stops after this title');
    await at(w, 560);
    await vi.advanceTimersByTimeAsync(1000);
    await flushPromises();
    expect(timeline()).toContain('stopped 600000');
    const { toastState } = await import('../src/toast');
    expect(toastState.text).toBe('Sleep timer: stopped after this title. Good night!');
  });

  it('? lists the keys, Escape closes the list and then an open menu', async () => {
    const w = await open('7', { t: '1' });
    await press('?');
    expect(w.findAll('.p-keys tr')).toHaveLength(16);
    expect(w.get('.p-keys tr').html()).toContain('<kbd>Space</kbd> / <kbd>K</kbd>');
    await press('Escape');
    expect(w.find('.p-keys').exists()).toBe(false);
    await btn(w, 'Settings').trigger('click');
    await press('Escape');
    expect(w.find('.p-menu').exists()).toBe(false);
    await btn(w, 'Settings').trigger('click');
    await btn(w, 'Keyboard shortcuts ?').trigger('click');
    expect(w.find('.p-keys').exists()).toBe(true);
  });

  it('a song: its words follow the music, a line jumps there, Y hides them; a song without words says so', async () => {
    const song = { id: 80, type: 'track', title: 'Lied', grandparentTitle: 'Band', parentTitle: 'Album', duration: 200000, Media: [{}] };
    let w = await open('80', { t: '1' }, {
      'GET /library/metadata/80': md(song), 'GET /library/metadata/80/decision': { method: 'direct', allowed: true }, 'GET /library/metadata/80/chapters': { MediaContainer: {} },
      'GET /library/metadata/80/lyrics': { synced: true, lines: [{ t: 0, text: 'eins' }, { t: 10000, text: 'zwei' }, { t: 20000 }] },
    });
    expect(w.get('.p-top .dim').text()).toContain('Band · Album');
    await at(w, 12);
    expect(w.get('.p-lyrics .now').text()).toBe('zwei');
    await w.findAll('.p-lyrics p')[0].trigger('click');
    expect(vid(w).currentTime).toBe(0);
    await press('y');
    expect(w.find('.p-lyrics').exists()).toBe(false);
    expect(localStorage.getItem('lyricsOn')).toBe('0');
    w.unmount();
    w = await open('80', { t: '1' }, { 'GET /library/metadata/80': md(song), 'GET /library/metadata/80/decision': { method: 'direct', allowed: true } });
    await press('y');
    expect(w.get('.p-notice').text()).toBe('No lyrics for this song');
  });

  it('"What happened so far": the end of the episode before, nothing saved, then the episode from its place', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const before = { ...EP, id: 31, title: 'Before', index: 1 };
    let w = await open('31', { t: '1200', until: '1380', then: '32', at: '30' }, {
      'GET /library/metadata/31': md({ ...before, duration: 1500000 }), 'GET /library/metadata/31/decision': { method: 'direct', allowed: true }, 'GET /library/metadata/31/chapters': { MediaContainer: {} },
    });
    expect(w.get('.p-top .dim').text()).toContain('What happened so far · S1E1 · Before');
    expect(w.get('.p-skip').text()).toBe('On to the episode ▸');
    await at(w, 1250);
    await vi.advanceTimersByTimeAsync(10000);
    expect(timeline()).toEqual([]);
    vid(w).dispatchEvent(new Event('playing'));
    await at(w, 1381);
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('32'));
    expect(router.currentRoute.value.query).toEqual({ t: '30' });
    w.unmount();
    w = await open('31', { t: '1200', until: '1380', then: '32', at: '30' }, {
      'GET /library/metadata/31': md({ ...before, duration: 1500000 }), 'GET /library/metadata/31/decision': { method: 'direct', allowed: true },
    });
    await router.push('/');
    await w.get('.p-skip').trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('32'));
  });

  it('a movie in two files: the part a place is in, and the next part at the end of the first', async () => {
    const long = { id: 8, type: 'movie', title: 'Lang', duration: 1200000, Media: [{ Part: [{ duration: 600000 }, { duration: 600000 }] }] };
    const w = await open('8', { t: '700' }, { 'GET /library/metadata/8': md(long), 'GET /library/metadata/8/decision': { method: 'direct', allowed: true }, 'GET /library/metadata/8/chapters': { MediaContainer: {} } });
    expect(decision()).toHaveLength(1);
    expect(decision()[0]).toMatch(/^quality=original&offset=100\.000.*&part=1$/);
    expect(vid(w).getAttribute('src')).toContain('/library/parts/8/file?part=1');
    await press('Home');
    await flushPromises();
    expect(decision().at(-1)).not.toContain('part=');
    vid(w).dispatchEvent(new Event('ended'));
    await flushPromises();
    expect(decision().at(-1)).toMatch(/offset=0\.000.*&part=1$/);
    expect(timeline()).toEqual([]);
  });

  it('a video the browser cannot play says so; N goes on to the next episode', async () => {
    let w = await open('7', { t: '1' });
    vid(w).dispatchEvent(new Event('error'));
    await flushPromises();
    expect(w.get('.p-msg h2').text()).toBe('This video could not be played. Try a lower quality in ⚙.');
    w.unmount();
    w = await open('32', { t: '100' });
    await press('n');
    await flushPromises();
    expect(timeline()).toContain('stopped 600000');
    expect(w.get('.p-next').text()).toContain('S1E2 · Two');
  });

  it('watching together: waiting for the others, following the room to its place and to another episode', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const { tg } = await import('../src/together');
    tg.code = 'room1'; tg.seq = 1; tg.members = [{ id: 1, name: 'anna' }];
    let room = { item: 32, position: 50000, paused: false, seq: 5, by: 'ben', members: [{ id: 1, name: 'anna' }, { id: 2, name: 'ben' }] };
    const w = await open('32', { t: '0', together: '1', joined: '1' }, { 'GET /api/together/room1': () => room, 'POST /api/together/room1': { seq: 2 }, 'DELETE /api/together/room1': {} });
    expect(w.get('.p-notice').text()).toBe('Waiting for the others — playing starts for everyone when you press play');
    expect(w.get('.p-top .dim').text()).toContain('together (waiting for others)');
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('Watching together: anna, ben');
    expect(w.get('.p-top .dim').text()).toContain('together with ben');
    expect(vid(w).currentTime).toBe(50);
    room = { ...room, item: 33, position: 0, seq: 6 };
    await vi.advanceTimersByTimeAsync(2000);
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('33'));
    expect(router.currentRoute.value.query).toEqual({ t: '0', together: '1' });
  });
});

describe('subtitles on the screen', () => {
  const SUBS = [{ key: '/library/streams/5', language: 'de', codec: 'srt' }];
  const withSubs = (decision: Answer = { method: 'direct', allowed: true }) => ({
    'GET /library/metadata/7': md({ ...HEAT, Media: [{ ...HEAT.Media[0], subtitles: SUBS }] }), 'GET /library/metadata/7/decision': decision,
  });
  /** The <video>'s text tracks, made up: each with its lines on the screen now. */
  function fakeTracks(v: HTMLVideoElement, cues: Record<string, unknown>[]) {
    const list = [{ mode: 'disabled', activeCues: cues, oncuechange: null as null | (() => void) }];
    Object.defineProperty(v, 'textTracks', { configurable: true, get: () => list });
    Object.defineProperty(v, 'clientHeight', { configurable: true, get: () => 500 });
    return list;
  }

  it('a converted stream starts at the place, so its lines move back by as much; one that cannot load is said', async () => {
    session.me = { ...(session.me as object), prefs: { subLang: 'de' } } as never;
    const w = await open('7', { t: '100' }, withSubs({ method: 'transcode', allowed: true }));
    const el = vid(w).querySelector('track')!;
    expect(el.getAttribute('src')).toBe('/library/streams/5?ticket=tk');
    const cues = [{ startTime: 130, endTime: 132 }, { startTime: 50, endTime: 101 }];
    Object.defineProperty(el, 'track', { value: { cues } });
    el.dispatchEvent(new Event('load'));
    expect(cues).toEqual([{ startTime: 30, endTime: 32 }, { startTime: 0, endTime: 1 }]);
    el.dispatchEvent(new Event('error'));
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('This subtitle can’t be shown here.');
  });

  it('the lines sit above the controls while they show, lifted as set, else where the browser puts them', async () => {
    session.me = { ...(session.me as object), prefs: { subLang: 'de', subLift: '2' } } as never;
    const w = await open('7', { t: '1' }, withSubs());
    const v = vid(w);
    const cue: Record<string, unknown> = {};
    const list = fakeTracks(v, [cue]);
    // Off and on again with C: the chosen track shows.
    await press('c');
    await press('c');
    expect(list[0].mode).toBe('showing');
    const bar = w.get('.p-bottom').element as HTMLElement;
    Object.defineProperty(bar, 'offsetHeight', { configurable: true, get: () => 100 });
    list[0].oncuechange!();
    expect(cue).toEqual({ snapToLines: false, lineAlign: 'end', line: 100 - 20 - 2 - 10 });
    // A bar taller than half the picture: only lifted.
    Object.defineProperty(bar, 'offsetHeight', { configurable: true, get: () => 400 });
    list[0].oncuechange!();
    expect(cue).toEqual({ snapToLines: true, lineAlign: 'start', line: -3 });
    session.me = { ...(session.me as object), prefs: { subLang: 'de' } } as never;
    list[0].oncuechange!();
    expect(cue).toEqual({ snapToLines: true, lineAlign: 'start', line: 'auto' });
  });
});

describe('more of the player', () => {
  const btn = (w: VueWrapper, text: string) => w.findAll('button').find(b => b.text().trim() === text || b.attributes('aria-label') === text)!;

  it('over the seek bar a still of that place comes after a moment; one that does not load goes; leaving hides it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const made: { src: string, onload?: () => void, onerror?: () => void }[] = [];
    vi.stubGlobal('Image', class { src = ''; onload?: () => void; onerror?: () => void; constructor() { made.push(this); } });
    const w = await open('7', { t: '1' });
    const bar = w.get('.seek');
    (bar.element as HTMLElement).getBoundingClientRect = () => ({ left: 0, width: 1000, top: 0, right: 1000, bottom: 10, height: 10, x: 0, y: 0, toJSON() {} });
    await bar.trigger('pointermove', { clientX: 255 });
    expect(w.get('.seek-tip').text()).toBe('2:33');
    expect(made).toHaveLength(0);
    vi.advanceTimersByTime(150);
    expect(made[0].src).toBe('/library/parts/7/frame?t=150&ticket=tk');
    made[0].onload!();
    await flushPromises();
    expect(w.get('.seek-tip img').attributes('src')).toBe('/library/parts/7/frame?t=150&ticket=tk');
    // The same ten seconds: not asked again; further on: the next one, which fails.
    await bar.trigger('pointermove', { clientX: 258 });
    vi.advanceTimersByTime(150);
    expect(made).toHaveLength(1);
    await bar.trigger('pointermove', { clientX: 500 });
    vi.advanceTimersByTime(150);
    made[1].onerror!();
    await flushPromises();
    expect(w.find('.seek-tip img').exists()).toBe(false);
    await bar.trigger('pointerleave');
    expect(w.find('.seek-tip').exists()).toBe(false);
  });

  it("the sound finds no place for the subtitle, or the server can't: said", async () => {
    session.me = { id: 1, username: 'anna', admin: true, prefs: { subLang: 'de' } } as never;
    const w = await open('7', { t: '1' }, {
      'GET /library/metadata/7': md({ ...HEAT, Media: [{ ...HEAT.Media[0], subtitles: [{ key: '/library/streams/5', language: 'de', codec: 'srt' }] }] }),
      'POST /library/streams/5/sync': { applied: false, message: 'No speech found' },
      'PUT /library/streams/5/timing': json({ error: 'Read-only folder' }, 500),
    });
    await btn(w, 'Subtitles (C)').trigger('click');
    await btn(w, 'Synchronize with the sound').trigger('click');
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('No speech found');
    await btn(w, 'Subtitles (C)').trigger('click');
    await btn(w, 'Earlier by 0.5 s').trigger('click');
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('Read-only folder');
  });

  it('the keys for a minute either way, the start and the end, the speed; Escape closes a menu first', async () => {
    const w = await open('7', { t: '100' });
    const v = vid(w);
    v.currentTime = 100; v.dispatchEvent(new Event('timeupdate'));
    await press('ArrowRight', { shiftKey: true });
    expect(v.currentTime).toBe(160);
    await press('j');
    expect(v.currentTime).toBe(150);
    await press('Home');
    expect(v.currentTime).toBe(0);
    await press('End');
    expect(v.currentTime).toBe(585);
    await press('>');
    expect(v.playbackRate).toBe(1.25);
    await press('<');
    await press('<');
    expect(v.playbackRate).toBe(0.75);
    await btn(w, 'Audio').trigger('click');
    expect(w.find('.p-menu').exists()).toBe(true);
    await press('Escape');
    expect(w.find('.p-menu').exists()).toBe(false);
    // Typed with Ctrl: not the player's.
    await press('ArrowRight', { ctrlKey: true });
    expect(v.currentTime).toBe(585);
  });

  it("the video's own events: waiting and playing, the browser's speed menu, the volume kept, a file that fails", async () => {
    const w = await open('7', { t: '1' });
    const v = vid(w);
    v.dispatchEvent(new Event('waiting'));
    await flushPromises();
    expect(w.find('.spinner').exists()).toBe(true);
    v.dispatchEvent(new Event('playing'));
    await flushPromises();
    expect(w.find('.spinner').exists()).toBe(false);
    v.playbackRate = 1.5; v.dispatchEvent(new Event('ratechange'));
    await flushPromises();
    expect(calls.some(c => c.method === 'POST' && JSON.stringify(c.body).includes('1.5'))).toBe(true);
    v.volume = 0.3; v.muted = true; v.dispatchEvent(new Event('volumechange'));
    expect(localStorage.getItem('muted')).toBe('1');
    v.dispatchEvent(new Event('error'));
    await flushPromises();
    expect(w.text()).toContain('This video could not be played. Try a lower quality in ⚙.');
  });

  it('picture in picture: refused by the browser said; when the small window shows, P closes it', async () => {
    Object.defineProperty(document, 'pictureInPictureEnabled', { configurable: true, value: true });
    try {
      const w = await open('7', { t: '1' });
      const v = vid(w) as HTMLVideoElement & { requestPictureInPicture: () => Promise<unknown> };
      v.requestPictureInPicture = vi.fn(() => Promise.reject(new Error('Not allowed now')));
      await press('p');
      await flushPromises();
      expect(w.get('.p-notice').text()).toBe('Not allowed now');
      const exit = vi.fn(() => Promise.resolve());
      Object.defineProperty(document, 'pictureInPictureElement', { configurable: true, value: v });
      Object.defineProperty(document, 'exitPictureInPicture', { configurable: true, value: exit });
      await press('p');
      expect(exit).toHaveBeenCalled();
    } finally {
      for (const k of ['pictureInPictureEnabled', 'pictureInPictureElement', 'exitPictureInPicture']) delete (document as unknown as Record<string, unknown>)[k];
    }
  });

  it('watching together: the room pausing pauses here; the room gone is said and left', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const { tg } = await import('../src/together');
    tg.code = 'room2'; tg.seq = 1; tg.members = [{ id: 1, name: 'anna' }, { id: 2, name: 'ben' }];
    let room: Answer = { item: 32, position: 10000, paused: true, seq: 5, by: 'ben', members: [{ id: 1, name: 'anna' }, { id: 2, name: 'ben' }] };
    const w = await open('32', { t: '10', together: '1' }, { 'GET /api/together/room2': () => room, 'POST /api/together/room2': { seq: 2 }, 'DELETE /api/together/room2': {} });
    const v = vid(w);
    await v.play();
    await flushPromises();
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(v.pause).toHaveBeenCalled();
    room = json({ error: 'That room is closed' }, 404);
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.get('.p-notice').text()).toBe('That room is closed');
    expect(tg.code).toBe('');
  });
});

describe('the end, the small window, the bar by hand', () => {
  const toEnd = async (w: VueWrapper) => {
    const v = vid(w);
    v.currentTime = 599; v.dispatchEvent(new Event('timeupdate'));
    v.dispatchEvent(new Event('ended'));
    await flushPromises();
  };

  it('nobody there: "still watching?" stops the player once its time is up', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    watching.autoRun = 3;
    const w = await open('32', { t: '590' });
    await toEnd(w);
    expect(w.get('.p-next').text()).toContain('stops in 30 s');
    // (Closing goes back to the page before, or to the title's page.)
    const back = vi.spyOn(router, 'back').mockImplementation(() => {}), away = vi.spyOn(router, 'replace');
    await vi.advanceTimersByTimeAsync(29000);
    expect(back.mock.calls.length + away.mock.calls.length).toBe(0);
    await vi.advanceTimersByTimeAsync(1000);
    expect(back.mock.calls.length + away.mock.calls.length).toBe(1);
    expect(w.find('.p-next').exists()).toBe(false);
    back.mockRestore(); away.mockRestore();
  });

  it('without playing on by itself: "Up next" waits, Escape takes it away and the player stays', async () => {
    session.me = { ...(session.me as object), prefs: { autoNext: '0' } } as never;
    const w = await open('32', { t: '590' });
    await toEnd(w);
    expect(w.get('.p-next').text()).toContain('Up next');
    expect(w.get('.p-next').text()).not.toContain(' s');
    await press('Escape');
    expect(w.find('.p-next').exists()).toBe(false);
    expect(router.currentRoute.value.params.id).toBe('32');
  });

  it('what was added to the queue comes next and leaves it; a movie with nothing after it closes the player', async () => {
    upQueue.list = [{ id: 7, type: 'movie', title: 'Heat' } as never];
    try {
      let w = await open('32', { t: '590' });
      await toEnd(w);
      expect(w.get('.p-next b').text()).toBe('Heat');
      await w.findAll('.p-next button').find(b => b.text() === 'Play now')!.trigger('click');
      await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('7'));
      expect(router.currentRoute.value.query).toEqual({ t: '0' });
      expect(upQueue.list).toEqual([]);
      w.unmount();
      w = await open('7', { t: '590' });
      const back = vi.spyOn(router, 'back').mockImplementation(() => {}), away = vi.spyOn(router, 'replace');
      await toEnd(w);
      expect(back.mock.calls.length + away.mock.calls.length).toBe(1);
      expect(w.find('.p-next').exists()).toBe(false);
      back.mockRestore(); away.mockRestore();
    } finally { upQueue.list = []; }
  });

  it('the next title while only the small window shows goes into it; refused, the big player comes back; closed while paused, playing ends', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const asked = vi.fn(() => Promise.reject(new Error('needs a click')));
    (HTMLMediaElement.prototype as unknown as Record<string, unknown>).requestPictureInPicture = asked;
    try {
      playing.small = true; playing.id = '7';
      const w = await open('7', { t: '1' });
      const v = vid(w);
      expect(asked).not.toHaveBeenCalled();
      v.dispatchEvent(new Event('loadedmetadata'));
      await flushPromises();
      expect(asked).toHaveBeenCalled();
      expect(router.currentRoute.value.params.id).toBe('7');
      v.pause();
      v.dispatchEvent(new Event('leavepictureinpicture'));
      vi.advanceTimersByTime(400);
      expect([playing.id, playing.small]).toEqual(['', false]);
    } finally { delete (HTMLMediaElement.prototype as unknown as Record<string, unknown>).requestPictureInPicture; }
  });

  it('the seek bar: pressed and dragged it follows the pointer, let go it seeks there; a cancel goes nowhere', async () => {
    const w = await open('7', { t: '1' });
    const bar = w.get('.seek');
    const el = bar.element as HTMLElement & { setPointerCapture: (n: number) => void };
    el.getBoundingClientRect = () => ({ left: 0, width: 1000, top: 0, right: 1000, bottom: 10, height: 10, x: 0, y: 0, toJSON() {} });
    el.setPointerCapture = vi.fn();
    await bar.trigger('pointerdown', { clientX: 400, button: 0, pointerId: 1 });
    expect(bar.attributes('aria-valuenow')).toBe('240');
    expect(bar.classes()).toContain('drag');
    await bar.trigger('pointermove', { clientX: 500 });
    expect(bar.attributes('aria-valuenow')).toBe('300');
    await bar.trigger('pointerleave');
    expect(w.find('.seek-tip').exists()).toBe(true);
    await bar.trigger('pointerup', { clientX: 500 });
    expect(vid(w).currentTime).toBe(300);
    await bar.trigger('pointerdown', { clientX: 100, button: 0, pointerId: 1 });
    await bar.trigger('pointercancel');
    expect(bar.classes()).not.toContain('drag');
    expect(vid(w).currentTime).toBe(300);
    await bar.trigger('pointerdown', { clientX: 100, button: 2 });
    expect(bar.classes()).not.toContain('drag');
  });

  it('full screen refused by the browser is said', async () => {
    const w = await open('7', { t: '1' });
    (w.get('.player').element as HTMLElement).requestFullscreen = vi.fn(() => Promise.reject(new Error('no')));
    await press('f');
    expect(w.get('.p-notice').text()).toBe('Full screen is not available here.');
  });
});
