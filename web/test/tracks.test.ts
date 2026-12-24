// The sound and subtitles a video starts with (src/tracks.ts): what was chosen for the title, else Settings → Playback.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item, type Stream, type Subtitle } from '../src/api';
import { setLang } from '../src/i18n';
import { audioName, chooseTracks, pickSub, rememberTracks, subCode, subName } from '../src/tracks';

const sub = (language: string, x: Partial<Subtitle> = {}): Subtitle => ({ key: language + JSON.stringify(x), language, ...x });
const aud = (language: string, x: Partial<Stream> = {}): Stream => ({ kind: 'audio', language, ...x });
const video = (auds: Stream[], subs: Subtitle[], trackPick?: { audio: string, subtitle: string }) =>
  ({ id: 7, type: 'movie', title: 'Heat', Media: [{ streams: auds, subtitles: subs }], trackPick }) as unknown as Item;
const prefs = (p: Record<string, string>) => { session.me = { prefs: p } as never; };

beforeEach(() => setLang('en'));
afterEach(() => { session.me = null; vi.unstubAllGlobals(); });

describe('names and codes', () => {
  it('a track is named by language, kind and channels', () => {
    expect(audioName(aud('ger', { codec: 'ac3', channels: 6, title: 'Kino' }))).toBe('German · AC3 · 5.1 · Kino');
    expect(audioName(aud('eng', { codec: 'aac', channels: 2 }))).toBe('English · AAC · Stereo');
    expect(subName(sub('ger', { forced: true }), 0)).toBe('German · forced');
    expect(subName({ key: 'x', file: 'film.srt' }, 0)).toBe('film.srt');
    expect(subName({ key: 'x' }, 2)).toBe('Subtitles 3');
    setLang('de');
    expect(subName(sub('eng', { sdh: true }), 0)).toBe('Englisch · SDH');
  });
  it('subtitles are kept as their language, with :forced or :sdh; none as off', () => {
    expect(subCode(sub('ger', { forced: true }))).toBe('de:forced');
    expect(subCode(sub('eng', { sdh: true }))).toBe('en:sdh');
    expect(subCode(null)).toBe('off');
  });
});

describe('picking subtitles of a language', () => {
  const subs = [sub('eng'), sub('ger', { forced: true }), sub('ger', { sdh: true }), sub('ger')];
  it('forced ones only when asked for', () => {
    expect(pickSub(subs, 'de', 'any', false)).toBe(2);
    expect(pickSub(subs, 'de', 'any', true)).toBe(1);
    expect(pickSub([sub('eng')], 'en', 'any', true)).toBe(-1);
  });
  it('SDH preferred or avoided', () => {
    expect(pickSub(subs, 'de', 'prefer', false)).toBe(2);
    expect(pickSub(subs, 'de', 'avoid', false)).toBe(3);
  });
  it('only forced ones there: taken all the same', () => {
    expect(pickSub([sub('ger', { forced: true })], 'de', 'any', false)).toBe(0);
  });
  it('what cannot be shown is left out', () => {
    expect(pickSub(subs, 'de', 'prefer', false, s => !s.sdh)).toBe(3);
    expect(pickSub(subs, 'fr', 'any', false)).toBe(-1);
  });
});

describe('what a video starts with', () => {
  const auds = [aud('eng'), aud('ger')], subs = [sub('eng'), sub('ger', { forced: true }), sub('ger')];
  it('without any choice: the first sound, no subtitles', () => {
    expect(chooseTracks(video(auds, subs))).toEqual({ audio: 0, sub: -1 });
    expect(chooseTracks(video([], []))).toEqual({ audio: -1, sub: -1 });
  });
  it("the title's own choice comes first", () => {
    prefs({ audioLang: 'en', subPrefLang: 'en', subMode: 'always' });
    expect(chooseTracks(video(auds, subs, { audio: 'de', subtitle: 'de:forced' }))).toEqual({ audio: 1, sub: 1 });
    expect(chooseTracks(video(auds, subs, { audio: 'de', subtitle: 'off' }))).toEqual({ audio: 1, sub: -1 });
  });
  it("a choice the file does not have falls back to the settings", () => {
    prefs({ audioLang: 'de' });
    expect(chooseTracks(video(auds, subs, { audio: 'fr', subtitle: 'fr' }))).toEqual({ audio: 1, sub: -1 });
  });
  it('subtitles in the language wanted when the sound is foreign, or always', () => {
    prefs({ audioLang: 'en', subPrefLang: 'de', subMode: 'foreign' });
    expect(chooseTracks(video(auds, subs))).toEqual({ audio: 0, sub: 2 });
    prefs({ audioLang: 'de', subPrefLang: 'de', subMode: 'foreign' });
    expect(chooseTracks(video(auds, subs)).sub).toBe(1);
    prefs({ audioLang: 'de', subPrefLang: 'de', subMode: 'foreign', subForced: '0' });
    expect(chooseTracks(video(auds, subs)).sub).toBe(-1);
    prefs({ audioLang: 'de', subPrefLang: 'de', subMode: 'always' });
    expect(chooseTracks(video(auds, subs)).sub).toBe(2);
  });
  it('the subtitles last switched on come back', () => {
    prefs({ subLang: 'eng', subPrefLang: 'de', subMode: 'always' });
    expect(chooseTracks(video(auds, subs)).sub).toBe(0);
  });
});

describe('keeping a choice', () => {
  it('is sent to the server and kept on the title', () => {
    const fetch = vi.fn(async () => new Response('{}', { headers: { 'content-type': 'application/json' } }));
    vi.stubGlobal('fetch', fetch);
    const it2 = video([], [], { audio: 'en', subtitle: 'off' });
    rememberTracks(it2, { subtitle: 'de:sdh' });
    expect(it2.trackPick).toEqual({ audio: 'en', subtitle: 'de:sdh' });
    expect(fetch).toHaveBeenCalledOnce();
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
    expect([url, init.method, init.body]).toEqual(['/api/items/7/tracks', 'PUT', '{"subtitle":"de:sdh"}']);
  });
  it('a track without a language is not kept', () => {
    const fetch = vi.fn();
    vi.stubGlobal('fetch', fetch);
    const it2 = video([], []);
    rememberTracks(it2, { audio: '' });
    rememberTracks(it2, { subtitle: 'de:other' });
    expect(it2.trackPick).toBeUndefined();
    expect(fetch).not.toHaveBeenCalled();
  });
});
