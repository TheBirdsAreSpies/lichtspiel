// Libraries (views/LibrariesView.vue, owner): what each shows, its settings, scans and jobs, folders, removing.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import LibrariesView from '../src/views/LibrariesView.vue';
import FolderPicker from '../src/components/FolderPicker.vue';
import { fakeServer, json, type Answer, type Call } from './server';

const LIBS = [
  { id: 1, key: '1', title: 'Filme', type: 'movie', paths: ['/media/Filme'], videoCount: 812, scannedAt: 1764930000, creditsDetection: true, scanIntervalMinutes: null, language: '' },
  { id: 2, key: '2', title: 'Serien', type: 'show', paths: ['/media/Serien', '/usb/Serien'], count: 40, videoCount: 1900, trash: 3, introDetection: false, scanIntervalMinutes: 60, language: 'en-US' },
];
const sections = (libs: unknown[] = LIBS) => ({ MediaContainer: { Directory: libs } });

let calls: Call[];
async function open(more: Record<string, Answer> = {}) {
  calls = fakeServer({
    'GET /library/sections': sections(), 'GET /api/settings': { settings: { metadata_language: 'de-DE' }, languages: [{ code: 'de-DE', name: 'Deutsch' }, { code: 'en-US', name: 'English' }] },
    'GET /api/metadata/status': { queued: 0, done: 0 }, 'PUT /library/sections/1': {}, 'PUT /library/sections/2': {}, 'POST /library/sections': {},
    'POST /library/sections/2/refresh': {}, 'POST /library/sections/2/intros': { episodes: 120 }, 'POST /library/sections/1/credits': { videos: 812 },
    'POST /library/sections/2/emptyTrash': { removed: 3 }, 'DELETE /library/sections/2': {}, 'GET /api/browse': (c: Call) => { const path = decodeURIComponent(c.path.split('path=')[1] || '') || '/media'; return { path, parent: '', dirs: [{ name: 'Neu', path: path + '/Neu' }] }; },
    ...more,
  });
  const w = mount(LibrariesView, { global: { plugins: [router], stubs: { teleport: true, OldServerImport: true, PlexSyncPanel: true } } });
  await flushPromises();
  return w;
}
const lib = (w: VueWrapper, i: number) => w.findAll('section.lib')[i];
const button = (w: VueWrapper | ReturnType<VueWrapper['get']>, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body ?? null);

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
});
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('each library', () => {
  it('shows its kind, counts, folders and settings; intros only for shows', async () => {
    const w = await open();
    expect(lib(w, 0).get('h2').text()).toBe('Filme Movies');
    expect(lib(w, 0).findAll('p.dim')[0].text()).toMatch(/^812 videos · last scan /);
    expect(lib(w, 1).findAll('p.dim')[0].text()).toBe('40 shows, 1900 videos · last scan never');
    expect(lib(w, 1).get('.small-text').text()).toBe('/media/Serien · /usb/Serien');
    expect(lib(w, 0).find('#in1').exists()).toBe(false);
    expect((lib(w, 1).get('#in2').element as HTMLInputElement).checked).toBe(false);
    expect((lib(w, 1).get('#iv2').element as HTMLSelectElement).value).toBe('60');
    expect((lib(w, 1).get('#la2').element as HTMLSelectElement).value).toBe('en-US');
    expect(lib(w, 0).get('#la1').findAll('option')[0].text()).toBe('Same as server (Deutsch)');
    expect(session.sections.map(s => s.title)).toEqual(['Filme', 'Serien']);
  });
  it('a setting is sent at once', async () => {
    const w = await open();
    await lib(w, 0).get('#cr1').setValue(false);
    await lib(w, 1).get('#iv2').setValue('');
    await lib(w, 1).get('#la2').setValue('de-DE');
    await lib(w, 0).get('#iv1').setValue('0');
    await flushPromises();
    expect(sent('PUT', '/library/sections/1')).toEqual([{ credits_detection: false }, { scan_interval_minutes: 0 }]);
    expect(sent('PUT', '/library/sections/2')).toEqual([{ scan_interval_minutes: null }, { language: 'de-DE' }]);
    expect(toastState.text).toBe('Saved');
  });
  it('a new details language that downloads them again says so', async () => {
    const w = await open({ 'PUT /library/sections/2': { refetching: 40 } });
    await lib(w, 1).get('#la2').setValue('de-DE');
    await flushPromises();
    expect(toastState.text).toBe('Downloading details for 40 movies and shows again — progress is shown at the top');
  });
  it('the details sources: one switched off, one moved up, and the usual ones back', async () => {
    const src = (own: boolean) => ({ sourcesOwn: own, sources: [{ id: 'tmdb', on: true }, { id: 'wikidata', on: true }, { id: 'omdb', on: false }, { id: 'plugins', on: true }] });
    const w = await open({ 'GET /library/sections': sections([{ ...LIBS[0], ...src(true) }, LIBS[1]]) });
    const box = lib(w, 0).get('ol.sources');
    expect(box.findAll('li label').map(l => l.text())).toEqual(['TMDB (needs a TMDB key)', 'Wikidata / Wikipedia', 'OMDb: plots from IMDb (needs an OMDb key)', 'Plugins']);
    expect(box.findAll('input').map(i => (i.element as HTMLInputElement).checked)).toEqual([true, true, false, true]);
    expect(lib(w, 1).find('ol.sources').exists()).toBe(false);
    await box.findAll('input')[3].setValue(false);
    await button(box.findAll('li')[1], '▲').trigger('click');
    await button(lib(w, 0), 'Usual sources').trigger('click');
    await flushPromises();
    expect(sent('PUT', '/library/sections/1')).toEqual([{ sources: ['tmdb', 'wikidata'] }, { sources: ['wikidata', 'tmdb'] }, { sources: null }]);
  });
  it('a music library: MusicBrainz by its name, switched off on its own', async () => {
    const music = { id: 3, key: '3', title: 'Musik', type: 'artist', paths: ['/media/Musik'], videoCount: 0, scanIntervalMinutes: null, language: '',
      sourcesOwn: false, sources: [{ id: 'musicbrainz', on: true }, { id: 'plugins', on: true }] };
    const w = await open({ 'GET /library/sections': sections([music]), 'PUT /library/sections/3': {} });
    const box = lib(w, 0).get('ol.sources');
    expect(box.findAll('li label').map(l => l.text())).toEqual(['MusicBrainz / Cover Art Archive', 'Plugins']);
    await box.findAll('input')[0].setValue(false);
    await flushPromises();
    expect(sent('PUT', '/library/sections/3')).toEqual([{ sources: ['plugins'] }]);
    setLang('de');
    await flushPromises();
    expect(lib(w, 0).get('ol.sources li label').text()).toBe('MusicBrainz / Cover Art Archive');
  });
  it('a setting the server refuses goes back to what it is there', async () => {
    const w = await open({ 'PUT /library/sections/1': json({ error: 'Not allowed' }, 403) });
    await lib(w, 0).get('#cr1').setValue(false);
    await lib(w, 0).get('#iv1').setValue('15');
    await flushPromises();
    expect(toastState.text).toBe('Not allowed');
    expect((lib(w, 0).get('#cr1').element as HTMLInputElement).checked).toBe(true);
    expect((lib(w, 0).get('#iv1').element as HTMLSelectElement).value).toBe('');
  });
});

describe('scans and jobs', () => {
  it('Scan now, and the list read again while it scans', async () => {
    const w = await open();
    vi.useFakeTimers();
    let n = 0;
    calls = fakeServer({ 'POST /library/sections/2/refresh': {}, 'GET /api/metadata/status': { queued: 0, done: 0 },
      'GET /library/sections': () => sections(LIBS.map(l => ({ ...l, scanning: l.id === 2 && n++ < 3 }))) });
    await button(lib(w, 1), 'Scan now').trigger('click');
    await vi.advanceTimersByTimeAsync(0);
    expect(toastState.text).toBe('Scanning Serien');
    expect(lib(w, 1).text()).toContain('scanning…');
    await vi.advanceTimersByTimeAsync(20000);
    const reads = calls.filter(c => c.path === '/library/sections').length;
    expect(lib(w, 1).text()).not.toContain('scanning…');
    await vi.advanceTimersByTimeAsync(20000);
    expect(calls.filter(c => c.path === '/library/sections').length).toBe(reads);
    w.unmount();
  });
  it('the jobs say how many they look at', async () => {
    const w = await open();
    await button(lib(w, 1), 'Detect intros').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Listening to 120 episodes for intros — progress is shown at the top');
    await button(lib(w, 0), 'Detect credits').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Checking 812 videos for credits — progress is shown at the top');
  });
  it('again for everything only after asking', async () => {
    const w = await open({ 'POST /library/sections/2/intros?all=1': { episodes: 1900 } });
    await lib(w, 1).get('.more > button').trigger('click');
    await button(lib(w, 1), 'Detect intros again (all seasons)').trigger('click');
    expect(sent('POST', '/library/sections/2/intros?all=1')).toEqual([]);
    expect(w.get('.modal').text()).toContain('Listen to every season of “Serien” again');
    await button(w.get('.modal'), 'Start').trigger('click');
    await flushPromises();
    expect(sent('POST', '/library/sections/2/intros?all=1')).toHaveLength(1);
  });
  it('the trash: emptied after asking, or said to be empty', async () => {
    const w = await open();
    await lib(w, 0).get('.more > button').trigger('click');
    await button(lib(w, 0), 'Empty trash').trigger('click');
    expect(toastState.text).toBe('The trash of “Filme” is empty');
    await lib(w, 1).get('.more > button').trigger('click');
    await button(lib(w, 1), 'Empty trash (3)').trigger('click');
    await button(w.get('.modal'), 'Empty trash').trigger('click');
    await flushPromises();
    expect(sent('POST', '/library/sections/2/emptyTrash')).toHaveLength(1);
    expect(toastState.text).toBe('3 items taken out');
  });
});

describe('name and folders', () => {
  it('changed and sent, the name only when it changed, empty rows left out', async () => {
    const w = await open();
    await button(lib(w, 1), 'Folders').trigger('click');
    const box = w.get('.modal');
    await box.findAll('.folder-row input')[1].setValue('  ');
    await button(box, 'Type a folder').trigger('click');
    await w.get('.modal').findAll('.folder-row input')[2].setValue(' /nas/Serien ');
    await button(box, 'Save').trigger('click');
    await flushPromises();
    expect(sent('PUT', '/library/sections/2')).toEqual([{ paths: ['/media/Serien', '/nas/Serien'] }]);
    expect(w.find('.modal').exists()).toBe(false);
  });
  it('not without a folder', async () => {
    const w = await open();
    await button(lib(w, 0), 'Folders').trigger('click');
    await w.get('#e-name').setValue('Kino');
    await button(w.get('.modal'), 'Remove').trigger('click');
    await button(w.get('.modal'), 'Save').trigger('click');
    expect(toastState.text).toBe('Give at least one folder in paths');
    expect(sent('PUT', '/library/sections/1')).toEqual([]);
  });
  it('a folder picked on the server is added', async () => {
    const w = await open();
    await button(lib(w, 0), 'Folders').trigger('click');
    await button(w.get('.modal'), 'Add folder…').trigger('click');
    await flushPromises();
    const picker = w.getComponent(FolderPicker);
    await picker.findAll('button').find(b => b.text() === '📁 Neu')!.trigger('click');
    await flushPromises();
    await picker.findAll('button').find(b => b.text() === 'Use this folder')!.trigger('click');
    await w.get('#e-name').setValue('Kino');
    await button(w.findAll('.modal')[0], 'Save').trigger('click');
    await flushPromises();
    expect(sent('GET', '/api/browse?path=%2Fmedia%2FNeu')).toHaveLength(1);
    expect(sent('PUT', '/library/sections/1')).toEqual([{ paths: ['/media/Filme', '/media/Neu'], name: 'Kino' }]);
  });
});

describe('adding and removing', () => {
  it('a new library with its folders', async () => {
    const w = await open();
    await w.get('#l-name').setValue('Musik');
    await w.get('#l-type').setValue('music');
    await w.get('#l-lang').setValue('en-US');
    await w.get('#l-paths').setValue('/media/Musik\n/usb/Musik');
    await button(w, 'Add library').trigger('click');
    await flushPromises();
    expect(sent('POST', '/library/sections')).toEqual([{ name: 'Musik', type: 'music', paths: '/media/Musik\n/usb/Musik', language: 'en-US' }]);
    expect(toastState.text).toBe('Library added; scanning');
    expect((w.get('#l-name').element as HTMLInputElement).value).toBe('');
  });
  it('removing only with the name typed', async () => {
    const w = await open();
    await button(lib(w, 1), 'Remove').trigger('click');
    const remove = () => w.get('.modal button.danger');
    expect(remove().attributes('disabled')).toBeDefined();
    await w.get('.modal input').setValue('Serien');
    await remove().trigger('click');
    await flushPromises();
    expect(sent('DELETE', '/library/sections/2')).toHaveLength(1);
    expect(toastState.text).toBe('Library removed');
  });
});
