// Sync with a running Plex server (components/PlexSyncPanel.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import PlexSyncPanel from '../src/components/PlexSyncPanel.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const STATE = {
  enabled: true, url: 'http://plex:32400', interval_minutes: 30, direction: 'both', watched: true, resume: true, ratings: false, markers: false, matches: false,
  accounts: [{ id: 1, plex_name: 'anna@plex', token_hint: '…x7', user_id: 1 }], path_map: [{ from: '/data/Filme', to: '/media/Filme' }],
  last: { finished_at: 1_700_000_000, accounts: [{ plex_name: 'anna@plex', user_id: 1, plex_items: 900, matched: 880, to_here: { watched: 5, unwatched: 0, resume: 2, ratings: 1 }, not_found: 2, not_found_examples: ['/data/Filme/x.mkv'] }] },
};
const LIBS = [{ title: 'Filme', paths: ['/media/Filme'] }, { title: 'Serien', paths: ['/media/Serien'] }];
async function open(routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/plex-sync': STATE, 'GET /api/users': { users: [{ id: 1, username: 'anna' }, { id: 2, username: 'ben', display_name: 'Ben' }] },
    'PUT /api/plex-sync': (c: Call) => ({ ...STATE, accounts: (c.body as { accounts: unknown[] }).accounts.map((_, i) => ({ id: i + 1, token_hint: '…n' + i, user_id: 1 })) }), 'GET /api/metadata/status': {}, ...routes });
  w = mount(PlexSyncPanel, { props: { libraries: LIBS }, global: { stubs: { teleport: true, FolderPicker: true } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const put = () => calls.filter(c => c.method === 'PUT').at(-1)?.body as Record<string, unknown>;

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('sync with Plex', () => {
  it('the saved settings; a saved token only by its end; the last report', async () => {
    const w = await open();
    expect((w.get('#px-url').element as HTMLInputElement).value).toBe('http://plex:32400');
    expect(w.get('input.token').attributes('placeholder')).toBe('Token …x7 (leave empty to keep)');
    expect(w.text()).toContain('5 watched, 0 unwatched, 2 resume points, 1 ratings');
    expect(w.text()).toContain('2 files were not found here — check the folder translation');
  });

  it('saved: an empty token keeps the old one, a new account with its token and person, translations without the empty ones', async () => {
    const w = await open();
    await button(w, 'Add a Plex account').trigger('click');
    const tokens = w.findAll('input.token');
    await tokens[1].setValue('  NEWTOKEN ');
    (w.findAll('.row')[1].findAll('option')[1].element as HTMLOptionElement).selected = true;  // (Ben)
    await w.findAll('.row')[1].get('select').trigger('change');
    await button(w, 'Add a translation').trigger('click');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(put()).toMatchObject({
      url: 'http://plex:32400', interval_minutes: 30, playlists: true,
      accounts: [{ id: 1, user_id: 1 }, { token: 'NEWTOKEN', user_id: 2 }],
      path_map: [{ from: '/data/Filme', to: '/media/Filme' }],
    });
    expect((put().accounts as Record<string, unknown>[])[0]).not.toHaveProperty('token', expect.anything());
    expect(toastState.text).toBe('Saved');
    // The fields are empty again, the new token now by its end.
    expect(w.findAll('input.token').map(i => (i.element as HTMLInputElement).value)).toEqual(['', '']);
    expect(w.findAll('input.token')[1].attributes('placeholder')).toContain('…n1');
  });

  it("the test lists Plex's folders; one chosen here becomes a translation, none takes it away", async () => {
    const w = await open({ 'POST /api/plex-sync/test': { server: 'Plex', version: '1.40', libraries: [{ title: 'Movies', type: 'movie', folders: [{ plex: '/data/Filme' }, { plex: '/data/Serien', suggested: '/media/Serien' }] }] } });
    await button(w, 'Test connection').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/plex-sync/test')?.body).toEqual({ url: 'http://plex:32400', account_id: 1 });
    const selects = w.findAll('.tlib select');
    expect((selects[0].element as HTMLSelectElement).value).toBe('/media/Filme');
    expect(selects[1].text()).toContain('/media/Serien (suggestion)');
    await selects[1].setValue('/media/Serien');
    await selects[0].setValue('');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(put().path_map).toEqual([{ from: '/data/Serien', to: '/media/Serien' }]);
  });

  it("a test that fails says why", async () => {
    const w = await open({ 'POST /api/plex-sync/test': json({ error: 'Plex did not answer' }, 502) });
    await button(w, 'Test connection').trigger('click');
    await flushPromises();
    expect(w.get('.err').text()).toBe('Plex did not answer');
  });

  it('sync now: saved first, then asked about until it is done', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    let running = true;
    const w = await open({ 'POST /api/plex-sync/run': {}, 'GET /api/plex-sync': () => ({ ...STATE, running, last: running ? STATE.last : { ...STATE.last, finished_at: 1_800_000_000 } }) });
    expect(w.text()).toContain('Syncing with Plex…');  // (a sync that runs already)
    running = false;
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.text()).not.toContain('Syncing with Plex…');
    expect(toastState.text).toBe('Sync with Plex finished');
    running = true;
    await button(w, 'Sync now').trigger('click');
    await flushPromises();
    expect(calls.filter(c => c.method !== 'GET').map(c => c.method + ' ' + c.path)).toEqual(['PUT /api/plex-sync', 'POST /api/plex-sync/run']);
    expect(button(w, 'Sync now').attributes('disabled')).toBeDefined();
  });

  it('leaving the page stops the asking', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    const w = await open({ 'GET /api/plex-sync': { ...STATE, running: true } });
    w.unmount();
    const before = calls.length;
    await vi.advanceTimersByTimeAsync(20000);
    expect(calls).toHaveLength(before);
  });

  it('a server without it: nothing', async () => {
    const w = await open({ 'GET /api/plex-sync': json({ error: 'Not found' }, 404) });
    expect(w.find('#px-url').exists() ? (w.get('#px-url').element as HTMLInputElement).value : '').toBe('');
  });
});
