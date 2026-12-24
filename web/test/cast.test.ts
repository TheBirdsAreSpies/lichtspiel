// Sending the video to a Chromecast (src/cast.ts), against a made-up Cast library: only in Chrome on a safe
// address, the TV's state and what it plays, the remote control, and the address the TV reaches the server at.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Fn = (e?: unknown) => void;
let ctxOn: Record<string, Fn[]>, rpcOn: Record<string, Fn[]>, updates: Fn[];
let session: { loadMedia: ReturnType<typeof vi.fn>, getCastDevice: () => unknown, getMediaSession: () => unknown } | null;
let castState: string, ms: { playerState: string, idleReason?: string, addUpdateListener: (f: Fn) => void };
let rp: Record<string, unknown>, rpc: Record<string, ReturnType<typeof vi.fn>>, ctx: Record<string, unknown>;

function fakeSdk() {
  ctxOn = {}; rpcOn = {}; updates = []; session = null; castState = 'NO_DEVICES_AVAILABLE';
  ms = { playerState: 'PLAYING', addUpdateListener: f => updates.push(f) };
  rp = { currentTime: 0, isPaused: false, isMuted: false, volumeLevel: 0.5, playerState: 'PLAYING' };
  rpc = { seek: vi.fn(), playOrPause: vi.fn(), muteOrUnmute: vi.fn(), setVolumeLevel: vi.fn() };
  ctx = {
    setOptions: vi.fn(), getCastState: () => castState, getCurrentSession: () => session,
    addEventListener: (t: string, f: Fn) => (ctxOn[t] ??= []).push(f), requestSession: vi.fn(() => Promise.reject(new Error('cancel'))), endCurrentSession: vi.fn(),
  };
  class Obj { constructor(...a: unknown[]) { Object.assign(this, { args: a }); } }
  const framework = {
    CastContext: { getInstance: () => ctx },
    RemotePlayer: function () { return rp; },
    RemotePlayerController: function () { return { ...rpc, addEventListener: (t: string, f: Fn) => (rpcOn[t] ??= []).push(f) }; },
    CastState: { NO_DEVICES_AVAILABLE: 'NO_DEVICES_AVAILABLE' },
    CastContextEventType: { CAST_STATE_CHANGED: 'cast', SESSION_STATE_CHANGED: 'session' },
    SessionState: { SESSION_STARTED: 'started', SESSION_RESUMED: 'resumed', SESSION_ENDED: 'ended' },
    RemotePlayerEventType: { CURRENT_TIME_CHANGED: 'time', IS_PAUSED_CHANGED: 'paused', VOLUME_LEVEL_CHANGED: 'volume', IS_MUTED_CHANGED: 'muted', PLAYER_STATE_CHANGED: 'state' },
  };
  const media = {
    DEFAULT_MEDIA_RECEIVER_APP_ID: 'CC1AD845', MediaInfo: Obj, GenericMediaMetadata: Obj, Track: Obj, TextTrackStyle: Obj, LoadRequest: Obj,
    StreamType: { BUFFERED: 'BUFFERED' }, TrackType: { TEXT: 'TEXT' }, TextTrackType: { SUBTITLES: 'SUBTITLES' },
    PlayerState: { IDLE: 'IDLE', BUFFERING: 'BUFFERING' }, IdleReason: { FINISHED: 'FINISHED', ERROR: 'ERROR' },
  };
  vi.stubGlobal('cast', { framework });
  vi.stubGlobal('chrome', { cast: { media, Image: Obj, AutoJoinPolicy: { ORIGIN_SCOPED: 'origin_scoped' } } });
}

const CHROME = 'Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/131.0 Safari/537.36';
function browser(ua: string, secure = true) {
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(ua);
  Object.defineProperty(window, 'isSecureContext', { value: secure, configurable: true });
}
// (The page would load Google's library; here the script is only noted.)
let added: HTMLScriptElement[] = [];
const scripts = () => added.filter(s => s.src.includes('cast_sender'));
/** A fresh cast.ts (it loads the library only once), its library there. */
async function ready() {
  vi.resetModules();
  const m = await import('../src/cast');
  browser(CHROME);
  m.initCast();
  window.__onGCastApiAvailable!(true);
  return m;
}
const fire = (on: Record<string, Fn[]>, t: string, e?: unknown) => on[t]?.forEach(f => f(e));
function tv() {
  session = { loadMedia: vi.fn(async () => {}), getCastDevice: () => ({ friendlyName: 'Wohnzimmer' }), getMediaSession: () => ms };
  fire(ctxOn, 'session', { sessionState: 'started' });
}
const MEDIA = { url: 'http://nas/video/7?t=1', type: 'video/mp4', title: 'Heat', subtitle: '1995', image: 'http://nas/t/7', at: 90 };

beforeEach(() => {
  fakeSdk(); added = [];
  vi.spyOn(document.head, 'append').mockImplementation((...n) => { added.push(...(n as HTMLScriptElement[])); });
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); delete window.__onGCastApiAvailable; });

describe('casting', () => {
  it('only Chrome (not Opera, Samsung or Silk) on a safe address loads the library, and only once', async () => {
    vi.resetModules();
    let m = await import('../src/cast');
    browser(CHROME, false);
    m.initCast();
    expect(scripts()).toHaveLength(0);
    for (const ua of [CHROME + ' OPR/115.0', 'Mozilla/5.0 Firefox/133.0']) {
      vi.resetModules();
      m = await import('../src/cast');
      browser(ua);
      m.initCast();
      expect(scripts()).toHaveLength(0);
    }
    vi.resetModules();
    m = await import('../src/cast');
    browser(CHROME);
    m.initCast(); m.initCast();
    expect(scripts()).toHaveLength(1);
  });

  it("the default receiver; a TV to pick when there is one; Chrome's list asked for, a cancel not an error", async () => {
    castState = 'NOT_CONNECTED';
    const m = await ready();
    expect(ctx.setOptions).toHaveBeenCalledWith({ receiverApplicationId: 'CC1AD845', autoJoinPolicy: 'origin_scoped' });
    expect(m.cast.available).toBe(true);
    fire(ctxOn, 'cast', { castState: 'NO_DEVICES_AVAILABLE' });
    expect(m.cast.available).toBe(false);
    m.castPick();
    expect(ctx.requestSession).toHaveBeenCalled();
  });

  it('a TV taking over and letting go: its name and volume, the player told once each', async () => {
    const m = await ready();
    const started = vi.fn(), ended = vi.fn();
    Object.assign(m.castHooks, { started, ended });
    tv();
    expect(m.cast).toMatchObject({ on: true, device: 'Wohnzimmer', volume: 0.5, muted: false });
    expect(started).toHaveBeenCalledTimes(1);
    m.castStop();
    expect(ctx.endCurrentSession).toHaveBeenCalledWith(true);
    fire(ctxOn, 'session', { sessionState: 'ended' });
    fire(ctxOn, 'session', { sessionState: 'ended' });
    expect(m.cast.on).toBe(false);
    expect(ended).toHaveBeenCalledTimes(1);
    m.castStop();
    expect(ctx.endCurrentSession).toHaveBeenCalledTimes(1);
  });

  it('a title on the TV from its place, with its subtitles in their size and colour; its end said once', async () => {
    const m = await ready();
    const finished = vi.fn(), failed = vi.fn();
    Object.assign(m.castHooks, { finished, failed });
    expect(await m.castLoad(MEDIA)).toBe(false);
    tv();
    const sub = { url: 'http://nas/sub/1.vtt', name: 'Deutsch', language: 'de', scale: 1.2, color: '#ffff00', background: true };
    expect(await m.castLoad({ ...MEDIA, sub })).toBe(true);
    const req = session!.loadMedia.mock.calls[0][0] as Record<string, never>;
    expect(req).toMatchObject({ currentTime: 90, autoplay: true, activeTrackIds: [1] });
    const mi = (req.args as unknown[])[0] as Record<string, never>;
    expect(mi).toMatchObject({ args: ['http://nas/video/7?t=1', 'video/mp4'], streamType: 'BUFFERED', metadata: { title: 'Heat', subtitle: '1995' } });
    expect(mi.tracks[0]).toMatchObject({ trackContentId: sub.url, trackContentType: 'text/vtt', name: 'Deutsch', language: 'de' });
    expect(mi.textTrackStyle).toMatchObject({ fontScale: 1.2, foregroundColor: '#FFFF00FF', backgroundColor: '#0000008C' });
    expect(m.cast).toMatchObject({ paused: false, buffering: false });
    updates.forEach(f => f());
    expect(finished).not.toHaveBeenCalled();
    Object.assign(ms, { playerState: 'IDLE', idleReason: 'FINISHED' });
    updates.forEach(f => f()); updates.forEach(f => f());
    expect(finished).toHaveBeenCalledTimes(1);
    expect(failed).not.toHaveBeenCalled();
  });

  it("a title the TV cannot play: false, no spinner; a failure while playing told to the player", async () => {
    const m = await ready();
    const failed = vi.fn();
    m.castHooks.failed = failed;
    tv();
    session!.loadMedia.mockRejectedValueOnce(new Error('LOAD_FAILED'));
    expect(await m.castLoad(MEDIA)).toBe(false);
    expect(m.cast.buffering).toBe(false);
    expect(await m.castLoad(MEDIA)).toBe(true);
    const req = session!.loadMedia.mock.calls[1][0] as Record<string, unknown>;
    expect(req.activeTrackIds).toBeUndefined();
    Object.assign(ms, { playerState: 'IDLE', idleReason: 'ERROR' });
    updates.at(-1)!();
    expect(failed).toHaveBeenCalledTimes(1);
  });

  it('the remote control: play and pause only with a title, a jump, the volume (unmuted when turned up); what the TV says', async () => {
    const m = await ready();
    tv();
    m.castToggle(); m.castPause();
    expect(rpc.playOrPause).not.toHaveBeenCalled();
    await m.castLoad(MEDIA);
    m.castToggle();
    expect(rpc.playOrPause).toHaveBeenCalledTimes(1);
    rp.isPaused = true;
    m.castPause();
    expect(rpc.playOrPause).toHaveBeenCalledTimes(1);
    m.castSeek(300);
    expect(rp.currentTime).toBe(300);
    expect(rpc.seek).toHaveBeenCalled();
    rp.isMuted = true;
    m.castVolume(0);
    expect(rpc.muteOrUnmute).not.toHaveBeenCalled();
    m.castVolume(0.8);
    expect(rpc.muteOrUnmute).toHaveBeenCalledTimes(1);
    expect(rp.volumeLevel).toBe(0.8);
    m.castMute();
    expect(rpc.muteOrUnmute).toHaveBeenCalledTimes(2);
    Object.assign(rp, { currentTime: 42, isPaused: true, volumeLevel: 0.3, isMuted: true, playerState: 'BUFFERING' });
    for (const e of ['time', 'paused', 'volume', 'muted', 'state']) fire(rpcOn, e);
    expect(m.cast).toMatchObject({ time: 42, paused: true, volume: 0.3, muted: true, buffering: true });
  });

  it("the address for the TV: this page's, or the server's LAN address when the page was opened as localhost", async () => {
    vi.resetModules();
    const m = await import('../src/cast');
    const { session: s } = await import('../src/api');
    s.status = { lan_url: 'http://192.168.1.10:8484/' } as never;
    const host = vi.spyOn(location, 'hostname', 'get');
    host.mockReturnValue('localhost');
    expect(m.castUrl('/video/7')).toBe('http://192.168.1.10:8484/video/7');
    host.mockReturnValue('kino.example');
    expect(m.castUrl('/video/7')).toBe(location.origin + '/video/7');
  });
});
