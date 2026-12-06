// The player (views/PlayerView.vue), with a made-up <video>: how a file plays (the server's decision, the
// quality of the account, where it starts), the keys, progress to the server, the end and the next episode.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { playing } from '../src/pip';
import { queue, watching } from '../src/queue';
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
