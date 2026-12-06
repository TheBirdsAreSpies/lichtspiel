// Reported problems (views/ReportsView.vue), downloads (views/DownloadsView.vue), search (views/SearchView.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import ReportsView from '../src/views/ReportsView.vue';
import DownloadsView from '../src/views/DownloadsView.vue';
import SearchView from '../src/views/SearchView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true, PosterCard: { props: ['item'], template: '<div class="card">{{ item.title }}</div>' } } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, can_download: true, prefs: {} } as never;
});
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('reported problems', () => {
  const REPORTS = { reports: [
    { id: 1, kind: 'audio', note: 'kein Ton\nab Minute 5', user: 'ben', at: 1_790_000_000, item: { id: 7, type: 'movie', title: 'Heat' } },
    { id: 2, kind: 'playback', at: 1_790_000_000, resolved: true, item: { id: 9, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 2 } },
    { id: 3, kind: 'weird', at: 1_790_000_000, item: { id: 11 } },
  ] };
  async function open(more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /api/reports': REPORTS, 'PUT /api/reports/1': {}, 'PUT /api/reports/2': {}, 'DELETE /api/reports/1': {}, ...more });
    const w = mount(ReportsView, { global });
    await flushPromises();
    return w;
  }

  it('each with its title, problem, who and a link to the title', async () => {
    const w = await open();
    const rows = w.findAll('tr').slice(1).map(r => r.findAll('td').map(c => c.text()));
    expect(rows[0].slice(0, 3)).toEqual(['Heat', 'Sound problem kein Ton\nab Minute 5', 'ben']);
    expect(rows[1].slice(0, 3)).toEqual(['Lost · S1E2 Pilot', 'Does not play / stops', '–']);
    // A title gone from the library: no link; an unknown kind as it came.
    expect(rows[2].slice(0, 2)).toEqual(['(removed)', 'weird']);
    expect(w.findAll('tr')[3].find('a').exists()).toBe(false);
    expect(w.findAll('tr')[1].get('a').attributes('href')).toContain('/item/7');
    expect(w.findAll('tr')[2].classes()).toContain('faded');
  });

  it('done, reopened, deleted after asking', async () => {
    const w = await open();
    await w.findAll('tr')[1].findAll('button')[0].trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PUT')).toEqual({ method: 'PUT', path: '/api/reports/1', body: { resolved: true } });
    expect(w.findAll('tr')[2].get('button').text()).toBe('Reopen');
    await w.findAll('tr')[2].get('button').trigger('click');
    await flushPromises();
    expect(calls.at(-2)).toEqual({ method: 'PUT', path: '/api/reports/2', body: { resolved: false } });
    await w.findAll('tr')[1].findAll('button')[1].trigger('click');
    expect(w.text()).toContain('Delete this report?');
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/reports/1')).toBe(true);
    expect(w.text()).not.toContain('Delete this report?');
  });

  it('none, and an error', async () => {
    let w = await open({ 'GET /api/reports': { reports: [] } });
    expect(w.text()).toContain('No problems reported.');
    w = await open({ 'GET /api/reports': json({ error: 'Admins only' }, 403) });
    expect(w.get('.err').text()).toBe('Admins only');
  });

  it('what could not be changed is said', async () => {
    const w = await open({ 'PUT /api/reports/1': json({ error: 'Not found' }, 404) });
    await w.findAll('tr')[1].findAll('button')[0].trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Not found');
  });
});

describe('downloads', () => {
  const dl = (id: number, state: string, x: Record<string, unknown> = {}) => ({ id, state, quality: '720p-2', progress: 0, parts: 1, url: `/api/downloads/${id}/file`,
    item: { id: 100 + id, type: 'movie', title: 'Film ' + id }, ...x });
  const LIST = { allowed: true, keep_days: 7, queued: 0, converting: 0, ready: 2, failed: 1, downloads: [
    dl(1, 'ready', { size: 1_500_000_000, expires_at: 1_790_000_000 }),
    dl(2, 'ready', { parts: 2, quality: 'original' }),
    dl(3, 'failed', { error: 'ffmpeg failed', item: { id: 9, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 2 } }),
    dl(4, 'ready', { item: { id: 5 } }),
  ] };
  async function open(more: Record<string, Answer> = {}) {
    calls = fakeServer({ 'GET /api/downloads': LIST, 'POST /api/downloads/3/retry': {}, 'DELETE /api/downloads/1': {}, 'DELETE /api/downloads/5': {},
      'DELETE /api/downloads': { removed: 3 }, 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...more });
    const w = mount(DownloadsView, { global });
    await flushPromises();
    return w;
  }
  const rows = (w: VueWrapper) => w.findAll('.dl-row');

  it('each with its quality, state, size; parts saved one by one; the failed one can be tried again', async () => {
    const w = await open();
    expect(w.text()).toContain('Converted copies are kept on the server for 7 days.');
    expect(w.text()).toContain('2 ready · 1 failed');
    expect(rows(w)[0].text()).toContain('720p 2 Mbps · Ready · 1.5 GB · kept until');
    expect(rows(w)[1].findAll('button').map(b => b.text())).toEqual(['Save part 1', 'Save part 2', '✕']);
    expect(rows(w)[2].text()).toContain('Lost · S1E2 Pilot');
    expect(rows(w)[2].get('.err').text()).toBe('ffmpeg failed');
    expect(rows(w)[3].text()).toContain('(no longer in the library)');
    await button(w, 'Try again').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'POST' && c.path === '/api/downloads/3/retry')).toBe(true);
    await rows(w)[0].findAll('button').at(-1)!.trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/downloads/1')).toBe(true);
    await button(w, 'Clear finished').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.path === '/api/downloads?state=finished')).toBe(true);
    expect(toastState.text).toBe('3 removed');
  });

  it('one converting: asks before stopping it, and the list is asked for again while it converts', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const list = { ...LIST, ready: 0, failed: 0, converting: 1, downloads: [dl(5, 'converting', { progress: 40 })] };
    const w = await open({ 'GET /api/downloads': list });
    expect(w.text()).toContain('1 being converted');
    expect(rows(w)[0].text()).toContain('Converting 40 %');
    expect(rows(w)[0].get('.dlbar i').attributes('style')).toContain('width: 40%');
    await rows(w)[0].get('button').trigger('click');
    expect(w.text()).toContain('Stop converting “Film 5” and remove it?');
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
    await button(w, 'Remove').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/downloads/5')).toBe(true);
    const asked = calls.filter(c => c.path === '/api/downloads').length;
    await vi.advanceTimersByTimeAsync(2000);
    expect(calls.filter(c => c.path === '/api/downloads').length).toBe(asked + 1);
    // Gone from the page: no more asking.
    w.unmount();
    await vi.advanceTimersByTimeAsync(6000);
    expect(calls.filter(c => c.path === '/api/downloads').length).toBe(asked + 1);
  });

  it("switched off; the owner can see everyone's", async () => {
    let w = await open({ 'GET /api/downloads': { ...LIST, allowed: false, downloads: [], ready: 0, failed: 0 } });
    expect(w.text()).toContain('Downloads are switched off for your account.');
    expect(w.text()).toContain('Nothing downloaded yet.');
    w = await open({ 'GET /api/downloads?all=1': { ...LIST, downloads: [dl(1, 'ready', { user: 'ben' })] } });
    await w.get('label.check input').setValue(true);
    await flushPromises();
    expect(rows(w)).toHaveLength(1);
    expect(rows(w)[0].text()).toContain('· ben');
    session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
    w = await open();
    expect(w.find('label.check').exists()).toBe(false);
  });
});

describe('search', () => {
  async function search(q: string, answer: Answer) {
    calls = fakeServer({ ['GET /hubs/search?query=' + encodeURIComponent(q)]: answer });
    await router.push({ path: '/search', query: q ? { q } : {} });
    const w = mount(SearchView, { global });
    await flushPromises();
    return w;
  }
  const meta = (items: { type: string, title: string }[]) => ({ MediaContainer: { Metadata: items.map((x, i) => ({ id: i + 1, ...x })) } });

  it('grouped by kind when there are several', async () => {
    const w = await search('lost & found', meta([{ type: 'movie', title: 'Lost Highway' }, { type: 'show', title: 'Lost' }, { type: 'movie', title: 'Lost River' }, { type: 'thing', title: 'X' }]));
    expect(calls[0].path).toBe('/hubs/search?query=lost%20%26%20found');
    expect(w.get('h1').text()).toBe('Search: lost & found');
    expect(w.findAll('h2').map(h => h.text())).toEqual(['Movies 2', 'Shows 1', 'Other 1']);
  });

  it('one kind without a heading; nothing found; an error', async () => {
    let w = await search('heat', meta([{ type: 'movie', title: 'Heat' }]));
    expect(w.findAll('h2')).toHaveLength(0);
    expect(w.findAll('.card').map(c => c.text())).toEqual(['Heat']);
    w = await search('zzz', meta([]));
    expect(w.text()).toContain('Nothing found.');
    w = await search('x', json({ error: 'Server error' }, 500));
    expect(w.get('.err').text()).toBe('Server error');
    w = await search('', meta([]));
    expect(calls).toHaveLength(0);
    expect(w.text()).toContain('Nothing found.');
  });

  it('an answer for an earlier search that comes late is dropped', async () => {
    let first!: (v: unknown) => void;
    calls = fakeServer({
      'GET /hubs/search?query=a': () => new Promise(r => { first = r; }),
      'GET /hubs/search?query=ab': meta([{ type: 'movie', title: 'Abyss' }]),
    });
    await router.push({ path: '/search', query: { q: 'a' } });
    const w = mount(SearchView, { global });
    await router.push({ path: '/search', query: { q: 'ab' } });
    await flushPromises();
    first(meta([{ type: 'movie', title: 'Alien' }]));
    await flushPromises();
    expect(w.findAll('.card').map(c => c.text())).toEqual(['Abyss']);
  });
});
