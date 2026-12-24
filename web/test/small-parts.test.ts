// Small parts: asking for a line (AskDialog), signing in a device by its code (LinkForm), the review sites' scores
// (ScoreBadges), a title's file (MediaPanel), its sound and subtitles (TrackPicker), the advanced filters
// (AdvancedFilters) and the plugins a settings search found (PluginHits).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item, type Media } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import AdvancedFilters from '../src/components/AdvancedFilters.vue';
import AskDialog from '../src/components/AskDialog.vue';
import LinkForm from '../src/components/LinkForm.vue';
import MediaPanel from '../src/components/MediaPanel.vue';
import PluginHits from '../src/components/PluginHits.vue';
import ScoreBadges from '../src/components/ScoreBadges.vue';
import TrackPicker from '../src/components/TrackPicker.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { plugins: [router], stubs: { teleport: true, Icon: true } };
function mountIt(c: object, props: Record<string, unknown>, routes: Record<string, Answer> = {}) {
  calls = fakeServer(routes);
  w = mount(c as never, { props: props as never, global, attachTo: document.body });
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('asking for a line', () => {
  it('trimmed; empty not taken unless allowed; cancel says null', async () => {
    let w = mountIt(AskDialog, { title: 'Name', value: 'Old' });
    await w.get('input').setValue('  New name ');
    await w.get('form').trigger('submit');
    expect(w.emitted('done')).toEqual([['New name']]);
    await w.get('input').setValue('   ');
    expect(button(w, 'Save').attributes('disabled')).toBeDefined();
    await w.get('form').trigger('submit');
    expect(w.emitted('done')).toHaveLength(1);
    await button(w, 'Cancel').trigger('click');
    expect(w.emitted('done')![1]).toEqual([null]);
    w.unmount();
    w = mountIt(AskDialog, { title: 'PIN', password: true, allowEmpty: true, ok: 'Set' });
    expect(w.get('input').attributes('type')).toBe('password');
    await button(w, 'Set').trigger('click');
    expect(w.emitted('done')).toEqual([['']]);
  });

  it('a password is taken as typed, spaces too', async () => {
    const w = mountIt(AskDialog, { title: 'Password', password: true });
    await w.get('input').setValue(' pa ss ');
    await w.get('form').trigger('submit');
    expect(w.emitted('done')).toEqual([[' pa ss ']]);
  });
});

describe('signing in a device', () => {
  it('the code from the QR address; signed in, said with the device and who', async () => {
    const w = mountIt(LinkForm, { code: 'ABCD' }, { 'POST /api/link/confirm': { device: 'Fire TV' } });
    await w.get('input').trigger('keydown', { key: 'Enter' });
    await flushPromises();
    expect(calls[0].body).toEqual({ code: 'ABCD' });
    expect(w.get('.ok').text()).toBe('Fire TV is signed in as anna.');
    expect((w.get('input').element as HTMLInputElement).value).toBe('');
    expect(button(w, 'Sign in device').attributes('disabled')).toBeDefined();
  });

  it('a wrong code says why', async () => {
    const w = mountIt(LinkForm, {}, { 'POST /api/link/confirm': json({ error: 'Unknown or expired code' }, 404) });
    await w.get('input').setValue('ZZZZ');
    await button(w, 'Sign in device').trigger('click');
    await flushPromises();
    expect(w.get('.err').text()).toBe('Unknown or expired code');
  });
});

describe("the review sites' scores", () => {
  it('in a fixed order, with their counts and links; none without a score', () => {
    const w = mountIt(ScoreBadges, { ratings: {
      metacritic: { score: 76, count: 30, count_label: 'reviews' }, imdb: { score: '8.3', votes: 700000, url: 'https://imdb.example/tt1' },
      tmdb: { score: '' }, rotten_tomatoes_audience: { score: '4.5/5', note: 'verified' },
    } });
    const b = w.findAll('.score');
    expect(b.map(x => x.get('b').text())).toEqual(['8.3', '4.5/5', '76']);
    expect(b[0].element.tagName).toBe('A');
    expect(b[0].attributes('href')).toBe('https://imdb.example/tt1');
    expect(b[0].attributes('title')).toBe('IMDb: 8.3 · 700,000 votes');
    expect(b[1].element.tagName).toBe('DIV');
    expect(b[1].attributes('title')).toBe('Rotten Tomatoes audience: 4.5/5 — verified');
    expect(b[2].text()).toContain('30 reviews');
  });

  it('nothing: no badges', () => {
    expect(mountIt(ScoreBadges, { ratings: null }).find('.scores').exists()).toBe(false);
  });
});

describe("a title's file", () => {
  const MEDIA = { container: 'matroska', size: 4_000_000_000, videoCodec: 'hevc', width: 3840, height: 2160, bitDepth: 10, bitrate: 25_000, file: '/media/Filme/Heat.mkv',
    streams: [{ kind: 'audio', language: 'de', codec: 'ac3', channels: 6 }, { kind: 'audio', language: 'en', codec: 'truehd', channels: 8, title: 'Atmos' }],
    subtitles: [{ language: 'de' }, { language: 'de', forced: true }, { language: 'en' }], Part: [{}, {}] };
  it('type and size, picture, each audio track, bitrate, subtitles once per language, path, parts, how it plays', async () => {
    const w = mountIt(MediaPanel, { item: { id: 7, type: 'movie' } as Item, media: MEDIA as unknown as Media, playId: 7 },
      { 'GET /library/metadata/7/decision': { method: 'remux', reasons: ['Audio not supported'] } });
    await flushPromises();
    const t = w.text();
    expect(t).toContain('MKV · 4.0 GB');
    expect(t).toContain('HEVC · 3840×2160 · 10-bit');
    expect(t).toContain('German · AC3 · 5.1');
    expect(t).toContain('English · TRUEHD · 7.1 · Atmos');
    expect(t).toContain('25.0 Mbit/s');
    expect(t).toContain('German, English');
    expect(t).toContain('/media/Filme/Heat.mkv');
    expect(t).toContain('2 files, played one after the other');
    expect(t).toContain('Repackaged on the fly (picture untouched) — Audio not supported');
  });

  it('a track: no picture or subtitles; without its decision no line', async () => {
    const w = mountIt(MediaPanel, { item: { id: 9, type: 'track' } as Item, media: { container: 'flac', audioCodec: 'flac', audioChannels: 2 } as unknown as Media, playId: 9 },
      { 'GET /library/metadata/9/decision': json({ error: 'x' }, 500) });
    await flushPromises();
    expect(w.text()).not.toContain('Video');
    expect(w.text()).toContain('FLAC · Stereo');
    expect(w.text()).not.toContain('In your browser');
  });
});

describe('the sound and subtitles of a title', () => {
  const it0 = () => ({ id: 7, type: 'movie', title: 'Heat', Media: [{
    streams: [{ kind: 'audio', language: 'de', codec: 'ac3', channels: 6 }, { kind: 'audio', language: 'en', codec: 'aac', channels: 2 }, { kind: 'audio', codec: 'aac' }],
    subtitles: [{ language: 'de' }, { language: 'en', sdh: true }],
  }] }) as unknown as Item;

  it('what plays now; another sound chosen and kept on the server; one without a language not choosable', async () => {
    const item = it0();
    const w = mountIt(TrackPicker, { it: item }, { 'PUT /api/items/7/tracks': {} });
    const [aud, sub] = w.findAll('.track-pick');
    expect(aud.text()).toBe('German · AC3 · 5.1');
    expect(sub.text()).toBe('none');
    await aud.trigger('click');
    const rows = w.findAll('.menu-row');
    expect(rows.map(r => r.attributes('aria-checked'))).toEqual(['true', 'false', 'false']);
    expect(rows[2].attributes('disabled')).toBeDefined();
    await rows[1].trigger('click');
    expect(calls[0]).toMatchObject({ method: 'PUT', path: '/api/items/7/tracks', body: { audio: 'en' } });
    expect(w.findAll('.track-pick')[0].text()).toBe('English · AAC · Stereo');
    expect(w.find('.menu').exists()).toBe(false);
  });

  it('subtitles: none or one, SDH kept as such; Escape closes the list', async () => {
    const w = mountIt(TrackPicker, { it: it0() }, { 'PUT /api/items/7/tracks': {} });
    await w.findAll('.track-pick')[1].trigger('click');
    expect(w.findAll('.menu-row').map(r => r.text())).toEqual(['None', 'German', 'English · SDH']);
    await w.findAll('.menu-row')[2].trigger('click');
    expect(calls[0].body).toEqual({ subtitle: 'en:sdh' });
    expect(w.findAll('.track-pick')[1].text()).toBe('English · SDH');
    await w.findAll('.track-pick')[1].trigger('click');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(w.find('.menu').exists()).toBe(false);
  });
});

describe('the advanced filters', () => {
  const FIELDS = { fields: [{ field: 'title', type: 'text' }, { field: 'year', type: 'number' }, { field: 'added_at', type: 'date' }, { field: 'unwatched', type: 'bool' }] };
  it('rules without a value left out; a field of another kind gets its first operator; any of them', async () => {
    const w = mountIt(AdvancedFilters, { rules: [], any: false }, { 'GET /api/filters': FIELDS });
    await flushPromises();
    await w.get('.rule input').setValue('heat');
    await w.get('.rule input').trigger('change');
    await button(w, '+ Add rule').trigger('click');
    await button(w, '+ Add rule').trigger('click');
    const rules = w.findAll('.rule');
    await rules[1].get('select').setValue('year');
    await rules[1].get('input').setValue('1995');
    await rules[1].get('input').trigger('change');
    await rules[2].get('select').setValue('unwatched');
    await w.get('#af-match').setValue('any');
    await button(w, 'Apply').trigger('click');
    expect(w.emitted('apply')).toEqual([[[{ field: 'title', op: 'contains', value: 'heat' }, { field: 'year', op: 'is', value: '1995' }, { field: 'unwatched', op: 'is', value: true }], true]]);
  });

  it('a date as a day; "within the last … days" as a number; remove all', async () => {
    const w = mountIt(AdvancedFilters, { rules: [{ field: 'added_at', op: 'gt', value: 1_700_000_000 }], any: true }, { 'GET /api/filters': FIELDS });
    await flushPromises();
    const date = w.get('.rule input');
    expect(date.attributes('type')).toBe('date');
    expect((date.element as HTMLInputElement).value).toBe('2023-11-14');
    await date.setValue('2024-01-01');
    await date.trigger('change');
    await w.findAll('.rule select')[1].setValue('in_last_days');
    expect(w.get('.rule input').attributes('type')).toBe('number');
    await w.get('.rule input').setValue('30');
    await w.get('.rule input').trigger('change');
    await button(w, 'Apply').trigger('click');
    expect(w.emitted('apply')![0]).toEqual([[{ field: 'added_at', op: 'in_last_days', value: '30' }], true]);
    await button(w, 'Remove all').trigger('click');
    expect(w.emitted('apply')![1]).toEqual([[], false]);
  });

  it('all empty: "any" is not kept', async () => {
    const w = mountIt(AdvancedFilters, { rules: [], any: true }, { 'GET /api/filters': FIELDS });
    await flushPromises();
    await button(w, 'Apply').trigger('click');
    expect(w.emitted('apply')).toEqual([[[], false]]);
  });
});

describe('the plugins a settings search found', () => {
  it('on or off; where each is set up and shown', () => {
    const w = mountIt(PluginHits, { plugins: [
      { id: 'a', name: 'Ambilight', enabled: true, user_panel: true, placement: 'both', description: 'Dims the lights' },
      { id: 'b', name: 'Backup', enabled: false, user_panel: true },
      { id: 'c', name: 'Clock', enabled: true, user_panel: true, placement: 'sidebar' },
    ] });
    const hits = w.findAll('.hit');
    expect(hits.map(h => h.findAll('a').map(a => a.text()))).toEqual([
      ['Plugin settings', 'Open its page', 'Settings → Account'], ['Plugin settings'], ['Plugin settings', 'Open its page'],
    ]);
    expect(hits[0].text()).toContain('on');
    expect(hits[1].get('.dim').text()).toBe('off');
    expect(hits[0].findAll('a')[1].attributes('href')).toContain('/plugin/a');
  });
});
