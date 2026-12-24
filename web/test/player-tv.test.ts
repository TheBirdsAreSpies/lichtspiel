// The player (views/PlayerView.vue) with a TV (Chromecast, cast.ts made up here): what is sent to the TV (the file
// as it is or a stream from the place, at most 1080p, the subtitle along), the TV's position, pause and volume shown
// and its controls steered, the TV taking over and handing back; the system's media keys and lock screen.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { reactive } from 'vue';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { playing } from '../src/pip';
import { queue, watching } from '../src/queue';
import { router } from '../src/router';
import { fakeServer, type Answer, type Call } from './server';

const tv = vi.hoisted(() => ({ load: vi.fn(async (_m: unknown) => true), seek: vi.fn(), toggle: vi.fn(), pause: vi.fn(), volume: vi.fn(), mute: vi.fn(), stop: vi.fn(), pick: vi.fn() }));
vi.mock('../src/cast', () => {
  const cast = reactive({ available: true, on: false, device: 'Wohnzimmer', paused: true, time: 0, volume: 1, muted: false, buffering: false });
  return {
    cast, castHooks: {} as Record<string, (() => void) | undefined>, initCast: () => {},
    castLoad: (m: unknown) => tv.load(m), castSeek: (s: number) => tv.seek(s), castToggle: () => tv.toggle(), castPause: () => tv.pause(),
    castVolume: (v: number) => tv.volume(v), castMute: () => tv.mute(), castStop: () => tv.stop(), castPick: () => tv.pick(),
    castUrl: (p: string) => 'http://lan' + p,
  };
});
const { cast, castHooks } = await import('../src/cast');
const PlayerView = (await import('../src/views/PlayerView.vue')).default;

let calls: Call[];
let w: VueWrapper | null = null;
const UHD = { id: 7, type: 'movie', title: 'Heat', year: 1995, duration: 600_000, thumb: '/library/metadata/7/thumb',
  Media: [{ height: 2160, container: 'mkv', streams: [{ kind: 'audio', index: 1, language: 'de' }],
    subtitles: [{ key: '/library/parts/7/subtitles/0', language: 'de', codec: 'subrip', embedded: true }] }] };
const EP = { id: 32, type: 'episode', title: 'Pilot', index: 4, parentIndex: 2, grandparentTitle: 'Lost', grandparentThumb: '/library/metadata/30/thumb', grandparentRatingKey: '30', duration: 600_000, Media: [{ height: 720 }] };
const md = (it: unknown) => ({ MediaContainer: { Metadata: [it] } });
const BASE: Record<string, Answer> = {
  'GET /api/ticket': { ticket: 'tk', expires: 9e9 },
  'GET /api/preroll': { urls: [] },
  'GET /library/metadata/7': md(UHD),
  'GET /library/metadata/32': md(EP),
  'GET /library/metadata/7/chapters': { MediaContainer: {} },
  'GET /library/metadata/32/chapters': { MediaContainer: {} },
  'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [EP] } },
  'GET /library/metadata/7/decision': { method: 'direct', allowed: true },
  'GET /library/metadata/32/decision': { method: 'remux', allowed: true, start: 98 },
  'POST /:/timeline': {},
  'GET /api/lyrics': {},
};
beforeEach(() => {
  const P = HTMLMediaElement.prototype as unknown as Record<string, unknown>;
  const state = new WeakMap<object, boolean>();
  Object.defineProperty(P, 'paused', { configurable: true, get() { return state.get(this) ?? true; } });
  Object.defineProperty(P, 'ended', { configurable: true, get() { return false; } });
  P.play = vi.fn(function (this: HTMLMediaElement) { state.set(this, false); this.dispatchEvent(new Event('play')); return Promise.resolve(); });
  P.pause = vi.fn(function (this: HTMLMediaElement) { if (state.get(this) === false) { state.set(this, true); this.dispatchEvent(new Event('pause')); } });
  P.load = vi.fn();
  setLang('en'); localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
  queue.items = []; watching.autoRun = 0; watching.sleep = null; playing.small = false; playing.id = '';
  Object.assign(cast, { on: false, paused: true, time: 0, volume: 1, muted: false, buffering: false });
  Object.values(tv).forEach(f => f.mockClear());
  tv.load.mockImplementation(async () => true);
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); document.body.innerHTML = ''; });

async function open(id: string, query: Record<string, string> = {}, routes: Record<string, Answer> = {}) {
  calls = fakeServer({ ...BASE, ...routes });
  await router.push({ name: 'play', params: { id }, query });
  w = mount(PlayerView, { props: { id, query }, global: { plugins: [router], stubs: { teleport: true, Icon: true, TogetherPeople: true } }, attachTo: document.body });
  await flushPromises();
  await flushPromises();
  return w;
}
const decision = () => calls.filter(c => c.path.includes('/decision')).map(c => decodeURIComponent(c.path.split('?')[1]));
const timeline = () => calls.filter(c => c.path.startsWith('/:/timeline')).map(c => new URL(c.path, 'http://x').searchParams.get('state'));
const sent = (n = -1) => tv.load.mock.calls.at(n)![0] as Record<string, unknown> & { sub?: Record<string, unknown> };
const vid = (w: VueWrapper) => w.get('video').element as HTMLVideoElement;
const press = async (key: string) => { document.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })); await flushPromises(); };

describe('on a TV', () => {
  it('a 4K file goes at most as 1080p, without the browser\'s codecs; the file as it is with the TV seeking in it, the subtitle along', async () => {
    cast.on = true;
    session.me = { ...(session.me as object), prefs: { subLang: 'de', subSize: '150', subBg: '0' } } as never;
    await open('7', { t: '120' });
    expect(decision()[0]).toBe('quality=1080p-20&offset=120.000');
    const m = sent();
    expect(m).toMatchObject({ type: 'video/mp4', title: 'Heat', at: 120, image: 'http://lan/library/metadata/7/thumb?ticket=' });
    expect(m.url).toBe('http://lan/library/parts/7/file?ticket=tk&X-Plex-Product=Chromecast&X-Plex-Device-Name=Wohnzimmer');
    expect(m.sub).toMatchObject({ url: 'http://lan/library/parts/7/subtitles/0?ticket=tk', language: 'de', scale: 1.5, background: false });
    expect(timeline()).toContain('playing');
    expect(w!.text()).toContain('Playing on Wohnzimmer');
    expect(vid(w!).getAttribute('src')).toBeNull();
  });

  it('a repackaged episode starts at its key frame on the TV; the TV failing says so', async () => {
    cast.on = true;
    tv.load.mockImplementation(async () => false);
    const w = await open('32', { t: '100' });
    const m = sent();
    expect(m.url).toBe('http://lan/video/transcode/32/stream.mp4?quality=original&offset=98.000&ticket=tk&X-Plex-Product=Chromecast&X-Plex-Device-Name=Wohnzimmer');
    expect(m).toMatchObject({ at: 0, title: 'Lost · S2E4 · Pilot', image: 'http://lan/library/metadata/30/thumb?ticket=' });
    expect(w.text()).toContain('The TV could not play this video.');
  });

  it("the TV's place, pause, buffering and volume show here; the controls steer the TV", async () => {
    cast.on = true;
    const w = await open('7', { t: '60' });
    cast.time = 75; cast.paused = false; cast.volume = 0.4; cast.muted = true; cast.buffering = true;
    await flushPromises();
    expect(timeline().at(-1)).toBe('playing');
    expect(w.find('.spinner').exists()).toBe(true);
    expect(w.text()).toContain('1:15');
    cast.paused = true;
    await flushPromises();
    expect(timeline().at(-1)).toBe('paused');
    await press(' ');
    expect(tv.toggle).toHaveBeenCalled();
    await press('ArrowRight');
    expect(tv.seek).toHaveBeenCalledWith(105);
    await press('ArrowUp');
    expect(tv.volume).toHaveBeenCalled();
    await press('m');
    expect(tv.mute).toHaveBeenCalled();
  });

  it('the TV takes over from the browser at the same place and hands back to it; a failure on the TV is said', async () => {
    const w = await open('7', { t: '30' });
    expect(vid(w).getAttribute('src')).toBe('/library/parts/7/file?ticket=tk');
    cast.on = true;
    castHooks.started!();
    await flushPromises();
    expect(vid(w).getAttribute('src')).toBeNull();
    expect(decision().at(-1)).toMatch(/^quality=1080p-20&offset=/);
    expect(tv.load).toHaveBeenCalledTimes(1);
    cast.on = false;
    castHooks.ended!();
    await flushPromises();
    expect(vid(w).getAttribute('src')).toBe('/library/parts/7/file?ticket=tk');
    castHooks.failed!();
    await flushPromises();
    expect(w.text()).toContain('The TV could not play this video.');
  });
});

describe("the system's media keys", () => {
  it('the lock screen shows the show, season and episode with the show\'s picture; its keys play, pause and jump', async () => {
    const handlers: Record<string, (d: { seekTime?: number }) => void> = {};
    const ms = { metadata: null as unknown, setActionHandler: (a: string, f: (d: { seekTime?: number }) => void) => { if (a === 'previoustrack') throw new Error('no'); handlers[a] = f; } };
    vi.stubGlobal('navigator', Object.assign(Object.create(navigator), { mediaSession: ms }));
    vi.stubGlobal('MediaMetadata', class { constructor(o: object) { Object.assign(this, o); } });
    const w = await open('32', { t: '100' });
    expect(ms.metadata).toMatchObject({ title: 'Pilot', artist: 'Lost · S2E4', album: '' });
    expect((ms.metadata as { artwork: { src: string }[] }).artwork[0].src).toContain('/library/metadata/30/thumb');
    const v = vid(w);
    handlers.pause({});
    await flushPromises();
    expect(v.pause).toHaveBeenCalled();
    handlers.play({});
    await flushPromises();
    handlers.seekto({ seekTime: 300 });
    handlers.seekto({});
    handlers.seekforward({});
    handlers.seekbackward({});
    handlers.nexttrack({});
    await flushPromises();
    expect(Object.keys(handlers).sort()).toEqual(['nexttrack', 'pause', 'play', 'seekbackward', 'seekforward', 'seekto']);
  });
});
