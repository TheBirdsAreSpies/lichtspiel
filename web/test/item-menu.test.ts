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
  if (!props.bare) await w.get('button[aria-label="More"]').trigger('click');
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

  it('the media info read now: each part and version with all its details; a file not read says so', async () => {
    const w = await open(MOVIE, { 'GET /library/metadata/7/mediainfo': { files: [
      { id: 7, part: 0, name: 'Heat - pt1.mkv', size: 4e9, bitrate: 1058, duration: 7_298_000, streams: [
        { kind: 'video', index: 0, codec: 'hevc', profile: 'Main', level: '3.1', width: 1280, height: 688, coded: '1280×688', aspect: 1.85, pixel_aspect: '1591:1600', frame_rate: 23.976, chroma: '4:2:0', color_space: 'bt709', refs: 1 },
        { kind: 'audio', index: 1, codec: 'aac', language: 'eng', channels: 6, sample_rate: 48000, bitrate: 224 },
        { kind: 'subtitle', index: 2, codec: 'subrip', language: 'eng', forced: true, sdh: true }] },
      { id: 7, part: 1, name: 'Heat - pt2.mkv', size: 4e9 },
      { id: 9, part: 0, name: 'Heat 4K.mkv', size: 9e9, streams: [{ kind: 'video', index: 0, codec: 'av1', dovi: true, dovi_profile: 8 }] },
    ] } });
    await choose(w, 'Media info');
    expect(w.findAll('.modal .info-file').map(h => h.text())).toEqual(['Part 1', 'Part 2', 'Version 2']);
    const box = w.findAll('.info-streams section').map(s => s.text());
    for (const x of ['HEVC (Main)', '3.1', '1.85:1', '1591:1600', '23.976 fps', '4:2:0', 'bt709']) expect(box[0]).toContain(x);
    expect(box[0]).not.toContain('Coded size');
    for (const x of ['English (eng)', '48 kHz', '224 kbit/s']) expect(box[1]).toContain(x);
    expect(box[2]).toContain('forced, SDH');
    expect(box[3]).toContain('Dolby Vision (Profile 8)');
    expect(w.get('.modal').text()).toContain('This file could not be read.');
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

  it('every action the server refuses says why, and the page is not told it changed', async () => {
    const no = json({ error: 'Refused' }, 500);
    const SHOW = { ...MOVIE, type: 'show', title: 'Lost', Media: [{ file: 'a' }, { file: 'b' }], extra: { metadata_source: 'tmdb' } };
    const routes = { 'PUT /api/items/7/watchlist': no, 'POST /:/scrobble': no, 'POST /api/continue/remove': no, 'POST /library/metadata/7/refresh': no,
      'DELETE /library/metadata/7/match': no, 'POST /library/metadata/7/theme': no, 'POST /library/metadata/7/split': no,
      'GET /library/metadata/7/history': no, 'POST /library/metadata/7/optimize': no, 'DELETE /library/metadata/7/optimize': no,
      'PUT /library/metadata/7/match': no, 'GET /library/metadata/7/matches': { matches: [{ source: 'tmdb', id: '1', title: 'Lost', score: 1 }] },
      'DELETE /library/metadata/7': no };
    const w = await open(SHOW, routes, { cont: true });
    const again = async (row: string) => {
      toastState.text = '';
      if (!w.find('.menu').exists()) await w.get('button[aria-label="More"]').trigger('click');
      await choose(w, row);
    };
    for (const row of ['Add to watchlist', 'Mark as watched', 'Remove from Continue Watching', 'Refresh metadata', 'Cut theme music', 'Split the merged versions', 'View play history']) {
      await again(row);
      expect(toastState.text, row).toBe('Refused');
    }
    expect(w.find('.modal').exists()).toBe(false);
    await again('Unmatch');
    await button(w, 'Unmatch').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Refused');
    await again('Fix match…');
    await w.get('.match-pick').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Refused');
    await again('Optimize…');
    await button(w, 'Optimize').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Refused');
    await button(w, 'Delete optimized versions').trigger('click');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Refused');
    await button(w, 'Cancel').trigger('click');
    await again('Delete…');
    await w.get('.modal input').setValue('Lost');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Refused');
    expect(w.emitted('changed')).toBeUndefined();
    expect(w.emitted('removed')).toBeUndefined();
  });

  it('each row opens its box; the queue takes the title; a phone that shares nothing gets the link box', async () => {
    session.me = { id: 1, username: 'anna', admin: true, can_delete: true, can_download: true, prefs: {} } as never;
    const w = await open(MOVIE);
    for (const [row, box] of [['Watch together', 'together-dialog-stub'], ['Play on …', 'play-on-dialog-stub'], ['Add to …', 'add-to-dialog-stub'],
      ['Download…', 'download-dialog-stub'], ['Grant access…', 'access-dialog-stub'], ['Report a problem', 'report-dialog-stub']]) {
      if (!w.find('.menu').exists()) await w.get('button[aria-label="More"]').trigger('click');
      await choose(w, row);
      expect(w.find(box).exists(), row).toBe(true);
    }
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Add to queue');
    expect(toastState.text).toBe('Added to the queue');
    // Sharing on a phone, put away again: nothing more; refused by the phone: the box with the link.
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    vi.stubGlobal('navigator', { ...navigator, share: vi.fn(async () => { throw Object.assign(new Error('no'), { name: 'AbortError' }); }) });
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Share');
    expect(w.find('.modal').exists()).toBe(false);
    expect(w.find('.menu').exists()).toBe(false);
    vi.stubGlobal('navigator', { ...navigator, share: vi.fn(async () => { throw new Error('not allowed'); }) });
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Share');
    expect(w.find('.modal input').exists()).toBe(true);
  });
});

describe("the owner's tools", () => {
  it('details again, deep analysis, theme music cut (or the folder theme said), merged versions taken apart', async () => {
    const show = { id: 30, type: 'show', title: 'Lost', librarySectionID: 2, Media: [{}, {}] };
    const w = await open(show, {
      'POST /library/metadata/30/refresh': { message: 'Details downloaded' }, 'POST /library/metadata/30/deepanalyze': {},
      'POST /library/metadata/30/theme': { folder_theme: '/tv/Lost/theme.mp3' }, 'POST /library/metadata/30/split': { split: 2 },
      'GET /api/metadata/status': {},
    });
    const again = async (text: string) => { await w.get('button[aria-label="More"]').trigger('click'); await choose(w, text); };
    await choose(w, 'Refresh metadata');
    expect(toastState.text).toBe('Details downloaded');
    await again('Deep analysis');
    expect(calls.some(c => c.path === '/library/metadata/30/deepanalyze')).toBe(true);
    expect(toastState.text).toBe('Analyzing — progress is shown at the top');
    await again('Cut theme music');
    expect(toastState.text).toContain('/tv/Lost/theme.mp3');
    await again('Split the merged versions');
    expect(toastState.text).toBe('2 versions are separate titles again');
    expect(w.emitted('changed')).toHaveLength(2);
  });

  it('unmatch asks first; no match without a source', async () => {
    let w = await open(MOVIE);
    expect(rows(w)).toContain('Match…');
    expect(rows(w)).not.toContain('Unmatch');
    w.unmount();
    w = await open({ ...MOVIE, extra: { metadata_source: 'tmdb' } }, { 'DELETE /library/metadata/7/match': { message: 'Unmatched' } });
    await choose(w, 'Unmatch');
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
    await button(w, 'Unmatch').trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ method: 'DELETE', path: '/library/metadata/7/match' });
    expect(toastState.text).toBe('Unmatched');
    expect(w.find('.modal').exists()).toBe(false);
  });

  it('a match search that finds nothing, or fails, says so; another search with another title', async () => {
    let n = 0;
    const w = await open(MOVIE, { 'GET /library/metadata/7/matches': () => (n++ ? json({ error: 'TMDB is not reachable' }, 502) : { matches: [] }) });
    await choose(w, 'Match…');
    expect(w.get('.modal').text()).toContain('Nothing found.');
    const [title, year] = w.findAll('.modal input');
    expect((title.element as HTMLInputElement).value).toBe('Heat');
    await title.setValue('Heat 2');
    await year.setValue('');
    await w.get('.modal form').trigger('submit');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/library/metadata/7/matches?title=Heat%202&year=');
    expect(w.get('.modal .err').text()).toBe('TMDB is not reachable');
  });

  it('optimizing: the quality chosen; what is there already, deleted only when asked again', async () => {
    const w = await open({ ...MOVIE, extra: { optimized: { quality: 'mobile', size: 1e9 } } }, {
      'POST /library/metadata/7/optimize': { videos: 1 }, 'DELETE /library/metadata/7/optimize': { removed: 1 }, 'GET /api/metadata/status': {},
    });
    await choose(w, 'Optimize…');
    expect(w.get('.modal').text()).toContain('Already optimized: Optimized for mobile (720p, 2 Mbps)');
    await w.get('.modal select').setValue('original');
    await button(w, 'Optimize').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path.endsWith('/optimize'))).toMatchObject({ method: 'POST', body: { quality: 'original' } });
    expect(toastState.text).toBe('Optimizing 1 video(s) — progress is shown at the top');
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Optimize…');
    await button(w, 'Delete optimized versions').trigger('click');
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
    expect(w.get('.modal .err').text()).toBe('Delete the optimized versions of this video?');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('1 optimized version(s) deleted');
    expect(w.emitted('changed')).toHaveLength(1);
  });
});

describe('sharing and the rest', () => {
  it('share: a link to its page, copied (or how to copy it); on a phone its own way to share', async () => {
    let w = await open(MOVIE);
    await choose(w, 'Share');
    expect((w.get('.modal input').element as HTMLInputElement).value).toMatch(/#\/item\/7$/);
    vi.stubGlobal('isSecureContext', false);
    let copies = false;
    document.execCommand = () => copies;
    await button(w, 'Copy link').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Press Ctrl+C to copy the link');
    copies = true;
    await button(w, 'Copy link').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Link copied');
    copies = false;
    const writeText = vi.fn(async () => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    vi.stubGlobal('isSecureContext', true);
    await button(w, 'Copy link').trigger('click');
    await flushPromises();
    expect(writeText).toHaveBeenCalledWith(expect.stringMatching(/#\/item\/7$/));
    expect(toastState.text).toBe('Link copied');
    w.unmount();

    const share = vi.fn(async () => {});
    vi.stubGlobal('navigator', { ...navigator, share });
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    w = await open({ id: 32, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost' });
    await choose(w, 'Share');
    expect(share).toHaveBeenCalledWith({ title: 'Lost · Pilot', url: expect.stringMatching(/#\/item\/32$/) });
    expect(w.find('.modal').exists()).toBe(false);
  });

  it('on Continue Watching: taken off there; a poster that can be selected says so', async () => {
    const w = await open({ ...MOVIE, viewOffset: 60_000 }, { 'POST /api/continue/remove': {} }, { card: true, cont: true, selectable: true });
    expect(rows(w)[0]).toBe('Select');
    await choose(w, 'Remove from Continue Watching');
    expect(calls.at(-1)).toMatchObject({ path: '/api/continue/remove', body: { ids: [7] } });
    expect(w.emitted('removed')).toHaveLength(1);
    await w.get('button[aria-label="More"]').trigger('click');
    await choose(w, 'Select');
    expect(w.emitted('select')).toHaveLength(1);
  });

  it("a poster's menu below its button, or above it where there is no room below; a click beside it closes it", async () => {
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(300);
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(200);
    const rect = (top: number) => vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ top, bottom: top + 30, left: 400, right: 430, width: 30, height: 30 } as DOMRect);
    rect(100);
    const w = await open(MOVIE, {}, { card: true });
    const menu = () => w.get('.item-menu').element as HTMLElement;
    expect([menu().style.left, menu().style.top]).toEqual(['230px', '134px']);
    await w.get('button[aria-label="More"]').trigger('click');
    rect(innerHeight - 50);
    await w.get('button[aria-label="More"]').trigger('click');
    await flushPromises();
    expect(menu().style.top).toBe(`${innerHeight - 50 - 304}px`);
    await new Promise(r => setTimeout(r, 0));
    document.body.click();
    await flushPromises();
    expect(w.find('.item-menu').exists()).toBe(false);
  });

  it("a season's tab: opened at it, the first entry focused, Escape back to the tab, the tab again closes it; its own page and details", async () => {
    // (The menu put on the page for real: the stand-in for Teleport draws it anew when it moves.)
    calls = fakeServer({});
    w = mount(ItemMenu, { props: { item: { id: 31, type: 'season', title: 'Season 1', parentTitle: 'Lost', librarySectionID: 2 } as unknown as Item, bare: true }, global: { ...global, stubs: { ...global.stubs, teleport: false } }, attachTo: document.body });
    const tab = document.createElement('button'); document.body.append(tab);
    const vm = w.vm as unknown as { openAt: (el: HTMLElement, toggle?: boolean) => Promise<void> };
    const entries = () => [...document.querySelectorAll<HTMLElement>('.item-menu .menu-row')];
    await vm.openAt(tab, true);
    expect(entries()[0].textContent).toBe('Open season');
    expect(entries().map(e => e.textContent)).toContain('Edit details');
    expect(document.activeElement).toBe(entries()[0]);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(entries()).toHaveLength(0);
    expect(document.activeElement).toBe(tab);
    await vm.openAt(tab, true);
    await vm.openAt(tab, true);
    expect(entries()).toHaveLength(0);
    await vm.openAt(tab);
    entries()[0].click();
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/31'));
  });

  it("deleted from a season's tab: the show's page says it; from an episode's page with its season still there: to the season", async () => {
    let w = await open({ id: 31, type: 'season', title: 'Season 1', parentTitle: 'Lost', leafCount: 3 }, { 'DELETE /library/metadata/31': { deleted: 3 } }, { bare: true });
    const tab = document.createElement('button'); document.body.append(tab);
    await (w.vm as unknown as { openAt: (el: HTMLElement) => Promise<void> }).openAt(tab);
    await choose(w, 'Delete…');
    expect(w.get('.modal').text()).toContain('Delete all 3 episodes of “Lost · Season 1”');
    await w.get('.modal input').setValue('Lost · Season 1');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(w.emitted('removed')).toHaveLength(1);
    w.unmount();
    await router.push('/item/32');
    w = await open({ id: 32, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentRatingKey: '31', sharedFile: { first: 1, last: 2 }, Media: [{ file: '/x' }] }, {
      'DELETE /library/metadata/32': { deleted: 1 }, 'GET /library/metadata/31': { MediaContainer: { Metadata: [{ id: 31, type: 'season' }] } },
    });
    await choose(w, 'Delete…');
    expect(w.get('.modal').text()).toContain('The file holds episodes 1–2; all of them go with it.');
    await w.get('.modal input').setValue('Pilot');
    await w.get('.modal form').trigger('submit');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/31'));
  });

  it('media info without a file, or not read yet; no answer on how the browser plays it: left out', async () => {
    let w = await open({ ...MOVIE, Media: [] }, {});
    await choose(w, 'Media info');
    expect(w.get('.modal').text()).toContain('This entry has no video file');
    w.unmount();
    w = await open({ ...MOVIE, Media: [{ file: '/m/x.avi', probed: false, Part: [{}, {}] }] }, {});
    await choose(w, 'Media info');
    expect(w.get('.modal').text()).toContain('not been read with ffprobe yet');
    expect(w.get('.modal').text()).toContain('2 files, played one after the other');
    expect(w.get('.modal').text()).toContain('Not measured yet');
    expect(w.get('.modal').text()).not.toContain('In your browser');
  });
});
