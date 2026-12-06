// The "⋯" of a title (components/ItemMenu.vue): what it offers to whom, watchlist and watched, the owner's
// tools, a match, the play history, the media info, deleting the file.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import ItemMenu from '../src/components/ItemMenu.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: { teleport: true, Icon: true, TogetherDialog: true, PlayOnDialog: true, AddToDialog: true, DownloadDialog: true, EditDetails: true, ReportDialog: true, AccessDialog: true },
};
const MOVIE = { id: 7, type: 'movie', title: 'Heat', year: 1995, librarySectionID: 1, duration: 10_200_000, Media: [{ file: '/m/Heat.mkv', container: 'mkv', size: 8e9, bitrate: 6000, requiredBandwidths: '9000,4000,2147483647', streams: [
  { kind: 'video', index: 0, codec: 'hevc', profile: 'Main 10', width: 3840, height: 2160, bit_depth: 10, color_transfer: 'smpte2084', default: true },
  { kind: 'audio', index: 1, codec: 'eac3', language: 'de', channels: 6, channel_layout: '5.1(side)' },
] }] };
async function open(item: Record<string, unknown>, routes: Record<string, Answer> = {}, props: Record<string, unknown> = {}) {
  calls = fakeServer(routes);
  w = mount(ItemMenu, { props: { item: item as unknown as Item, ...props }, global, attachTo: document.body });
  await w.get('button[aria-label="More"]').trigger('click');
  await flushPromises();
  return w;
}
const rows = (w: VueWrapper) => w.findAll('.menu-row').map(b => b.text());
async function choose(w: VueWrapper, text: string) {
  await w.findAll('.menu-row').find(b => b.text() === text)!.trigger('click');
  await flushPromises();
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, can_delete: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('the menu', () => {
  it('the owner gets the tools; someone else only what is theirs', async () => {
    let w = await open(MOVIE);
    expect(rows(w)).toEqual(expect.arrayContaining(['Refresh metadata', 'Match…', 'Optimize…', 'Grant access…', 'Media info', 'Delete…']));
    w.unmount();
    session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
    w = await open(MOVIE);
    expect(rows(w)).not.toContain('Refresh metadata');
    expect(rows(w)).not.toContain('Delete…');
    expect(rows(w)).not.toContain('Download…');
    expect(rows(w)).toContain('Add to watchlist');
  });

  it('watchlist and watched, said and told to the page', async () => {
    const w = await open({ ...MOVIE, watchlist: true, viewOffset: 60_000 }, { 'PUT /api/items/7/watchlist': {}, 'POST /:/scrobble': {}, 'POST /:/unscrobble': {} });
    expect(rows(w)).toContain('Remove from watchlist');
    // Started: "unwatched" is offered as well, to forget where it stopped.
    expect(rows(w).filter(r => r === 'Mark as unwatched')).toHaveLength(1);
    await choose(w, 'Remove from watchlist');
    expect(calls.at(-1)).toMatchObject({ method: 'PUT', path: '/api/items/7/watchlist', body: { watchlist: false } });
    expect(toastState.text).toBe('Removed from your watchlist');
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Mark as watched');
    expect(calls.at(-1)?.path).toBe('/:/scrobble?key=7');
    expect(w.emitted('changed')).toHaveLength(2);
  });

  it('a match: searched by the title of the file, one chosen', async () => {
    const w = await open({ ...MOVIE, extra: { file_title: 'Heat.1995.German', metadata_source: 'tmdb' } }, {
      'GET /library/metadata/7/matches': { matches: [{ source: 'tmdb', id: '949', title: 'Heat', year: 1995, score: 1.3 }, { source: 'tmdb', id: '1', title: 'Heat Wave', score: 0.42 }] },
      'PUT /library/metadata/7/match': { message: 'Details downloaded' },
    });
    await choose(w, 'Fix match…');
    expect(calls.at(-1)?.path).toBe('/library/metadata/7/matches?title=Heat.1995.German&year=1995');
    expect(w.findAll('.match-pick').map(b => b.get('.dim').text())).toEqual(['tmdb · fit 100%', 'tmdb · fit 42%']);
    await w.findAll('.match-pick')[0].trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ method: 'PUT', body: { source: 'tmdb', id: '949' } });
    expect(toastState.text).toBe('Details downloaded');
    expect(w.find('.match-pick').exists()).toBe(false);
  });

  it('the play history: who and when, a show by episode', async () => {
    const w = await open({ id: 30, type: 'show', title: 'Lost', librarySectionID: 2 }, { 'GET /library/metadata/30/history': { history: [
      { at: 1_700_000_000, user: 'ben', item: { id: 32, title: 'Pilot', index: 1, parentIndex: 1 } },
      { at: 1_690_000_000, manual: true, item: { id: 33, title: 'Tabula Rasa', index: 3, parentIndex: 1 } },
    ] } });
    await choose(w, 'View play history');
    const trs = w.findAll('.modal tr').slice(1).map(tr => tr.findAll('td').map(td => td.text()).slice(1));
    expect(trs).toEqual([['ben', 'S1E1 · Pilot', 'watched'], ['–', 'S1E3 · Tabula Rasa', 'marked as watched']]);
  });

  it('the media info: the file, the speed it needs, each stream; how this browser plays it', async () => {
    const w = await open(MOVIE, { 'GET /library/metadata/7/decision': { method: 'transcode', reasons: ['The browser cannot play HEVC'] } });
    await choose(w, 'Media info');
    const kv: Record<string, string> = {};
    for (const k of w.findAll('.kv')) { const d = [...k.element.children].map(x => x.textContent!.trim()); for (let i = 0; i < d.length; i += 2) kv[d[i]] = d[i + 1]; }
    expect(kv['File type']).toBe('MKV');
    expect(kv['Connection speed needed']).toBe('4.0–9.0 Mbit/s');
    expect(kv['In your browser']).toBe('Converted on the fly — The browser cannot play HEVC');
    expect(kv['HDR']).toBe('HDR10');
    expect(kv['Resolution']).toBe('3840×2160');
    expect(kv['Channels']).toBe('6 (5.1(side))');
    expect(w.findAll('.modal h3').map(h => h.text())).toEqual(['Video #0 · default', 'Audio #1']);
  });

  it("deleting: only once the name is typed; then on to the show's season, or the library", async () => {
    await router.push('/item/32');
    const w = await open({ id: 32, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentRatingKey: '31', librarySectionID: 2, Media: [{ file: '/x' }] }, {
      'DELETE /library/metadata/32': { deleted: 1 }, 'GET /library/metadata/31': json({ error: 'gone' }, 404),
    });
    await choose(w, 'Delete…');
    expect(w.get('.modal').text()).toContain('Delete “Lost · Pilot” from disk?');
    expect(button(w, 'Delete').attributes('disabled')).toBeDefined();
    await w.get('.modal form').trigger('submit');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
    await w.get('.modal input').setValue(' Pilot ');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/library/metadata/32')).toBe(true);
    expect(toastState.text).toBe('1 file(s) deleted');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/library/2'));
  });

  it('a whole show: every episode, said how many', async () => {
    const w = await open({ id: 30, type: 'show', title: 'Lost', leafCount: 121, librarySectionID: 2 });
    await choose(w, 'Delete…');
    expect(w.get('.modal').text()).toContain('Delete all 121 episodes of “Lost” from disk?');
  });

  it('a refused tool says why', async () => {
    const w = await open(MOVIE, { 'POST /library/metadata/7/analyze': json({ error: 'The file is gone' }, 404) });
    await choose(w, 'Analyze');
    expect(toastState.text).toBe('The file is gone');
  });
});
