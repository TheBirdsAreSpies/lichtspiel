// Cleaning up duplicates (views/DuplicatesView.vue): the copies side by side, the best marked; keeping one
// deletes the others after asking; "Keep them all"; the best everywhere at once; one library.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import DuplicatesView from '../src/views/DuplicatesView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const copy = (id: number, more: Record<string, unknown>) => ({
  id, versionOf: null, path: `/filme/Heat/${id}.mkv`, parts: 1, size: 8e9, bitrate: 6200, duration: 10_200_000, container: 'mkv', videoCodec: 'h264',
  resolution: '1080', bitDepth: 8, hdr: '', audio: [{ language: 'deu', codec: 'ac3', channels: 6, atmos: false }], subtitles: ['deu'], addedAt: 1_700_000_000,
  probed: true, watchedBy: 0, playlists: 0, sharedFile: false, best: false, ...more,
});
const HEAT = { id: 10, type: 'movie', title: 'Heat', year: 1995, sectionId: 1, thumb: '/library/metadata/10/thumb', best: 14, copies: [
  copy(14, { best: true, resolution: '4k', hdr: 'Dolby Vision', bitDepth: 10, videoCodec: 'hevc', size: 52e9, bitrate: 41000, subtitles: ['deu', 'eng'] }),
  copy(10, { watchedBy: 2, playlists: 1 }),
] };
const LOST = { id: 32, type: 'episode', title: 'Lost', episodeTitle: 'Pilot', season: 1, episode: 1, sectionId: 2, thumb: '/library/metadata/30/thumb', best: 40, copies: [
  copy(40, { best: true }), copy(32, { versionOf: 40 }),
] };

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, can_clean_duplicates: true, prefs: {} } as never;
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => { vi.unstubAllGlobals(); document.body.innerHTML = ''; });

async function open(routes: Record<string, Answer> = {}, query: Record<string, string> = {}) {
  calls = fakeServer({ 'GET /api/duplicates': { size: 2, groups: [HEAT, LOST] }, ...routes });
  await router.replace({ path: '/duplicates', query });
  const w = mount(DuplicatesView, { global });
  await flushPromises();
  return w;
}

describe('duplicates', () => {
  it('each title with its copies side by side, the best one marked', async () => {
    const w = await open();
    const heads = w.findAll('.dup h2').map(h => h.text());
    expect(heads).toEqual(['Heat', 'Lost']);
    expect(w.findAll('.dup .dup-head .dim').map(d => d.text())).toEqual(['1995 · 2 copies', 'S1E1 · Pilot · 2 copies']);
    const rows = w.findAll('.dup')[0].findAll('tr').map(r => r.findAll('th, td').map(c => c.text()));
    expect(rows[0]).toEqual(['', 'Copy 1Best', 'Copy 2']);
    expect(rows[1]).toEqual(['Picture', '4K · Dolby Vision · 10-bit · HEVC', '1080p · H264']);
    expect(rows[3]).toEqual(['Subtitles', 'German, English', 'German']);
    expect(rows[9]).toEqual(['Watched', 'not watched', 'watched by 2 · in 1 playlists']);
    expect(w.findAll('.dup')[1].text()).toContain('merged version');
    expect(rows[7]).toEqual(['Folder', '/filme/Heat', '/filme/Heat']);
  });

  it('keeping one asks first, with the files that go, then deletes them', async () => {
    const w = await open({ 'POST /api/duplicates/resolve': { ok: true, kept: 14, removed: 1, deleted: 1 } });
    await w.findAll('.dup')[0].findAll('button').filter(b => b.text() === 'Keep this one')[0].trigger('click');
    expect(w.get('.modal').text()).toContain('/filme/Heat/10.mkv');
    expect(calls.some(c => c.method === 'POST')).toBe(false);
    await button(w, 'Delete 1').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/duplicates/resolve')?.body).toEqual({ keep: 14, remove: [10] });
    expect(toastState.text).toBe('Kept one copy of “Heat”, deleted 1');
    expect(calls.filter(c => c.path === '/api/duplicates').length).toBe(2);
  });

  it('"Keep them all" marks the copies as meant to be there', async () => {
    const w = await open({ 'POST /api/duplicates/keep': { ok: true, marked: 2 } });
    await w.findAll('.dup')[1].findAll('button').find(b => b.text() === 'Keep them all')!.trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/duplicates/keep')?.body).toEqual({ ids: [40, 32] });
    expect(toastState.text).toBe('“Lost” is no longer shown here');
  });

  it('the best everywhere at once, after asking; a failure is counted', async () => {
    const w = await open({ 'POST /api/duplicates/resolve': (c: Call) => ((c.body as { keep: number }).keep === 40 ? json({ error: 'Busy' }, 409) : { ok: true }) });
    await button(w, 'Keep the best everywhere').trigger('click');
    expect(w.get('.modal').text()).toContain('In 2 titles the best copy is kept and 2 files are deleted');
    await button(w, 'Delete 2').trigger('click');
    await flushPromises();
    expect(calls.filter(c => c.path === '/api/duplicates/resolve').map(c => c.body)).toEqual([{ keep: 14, remove: [10] }, { keep: 40, remove: [32] }]);
    expect(toastState.text).toBe('1 cleaned up, 1 could not be');
  });

  it('one library from the address; none, or switched off, is said', async () => {
    let w = await open({ 'GET /api/duplicates?section=2': { size: 0, groups: [] } }, { section: '2' });
    expect(calls[0].path).toBe('/api/duplicates?section=2');
    expect((w.get('select').element as HTMLSelectElement).value).toBe('2');
    expect(w.text()).toContain('No duplicates.');
    w.unmount();
    w = await open({ 'GET /api/duplicates': json({ error: 'Cleaning up duplicates is switched off in the settings' }, 403) });
    expect(w.get('.err').text()).toBe('Cleaning up duplicates is switched off in the settings');
  });
});
