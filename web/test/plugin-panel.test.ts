// One plugin's own panel (components/PluginPanel.vue): its parts, buttons and what their answers bring, a
// code to type in elsewhere asked about until done.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { panels } from '../src/plugins';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import PluginPanel from '../src/components/PluginPanel.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const PANEL = {
  title: 'Trakt', text: 'Sync your history.', status: 'on',
  input: { action: 'find', placeholder: 'Title', label: 'Find' },
  items: [
    { title: 'Heat', href: '#/item/7', image: '/library/metadata/7/thumb', subtitle: '1995', status: 'synced', status_kind: 'ok', buttons: [{ label: 'Wish for it', action: 'add', plugin: 'wishlist', args: { id: 7 } }] },
    { title: 'Web', href: 'https://example.com/x', image: '//evil.example/x.png' },
    { title: 'Bad', href: 'javascript:alert(1)' },
  ],
  buttons: [{ label: 'Import', action: 'import', primary: true, working: 'Importing…' }, { label: 'Disconnect', action: 'disconnect', confirm: 'Disconnect Trakt?' }],
};
async function open(routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'POST /api/plugins/trakt/call/panel': PANEL, 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...routes });
  w = mount(PluginPanel, { props: { id: 'trakt', name: 'Trakt' }, global: { plugins: [router], stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1);
const actions = () => calls.filter(c => c.path.startsWith('/api/plugins/')).map(c => c.path.replace('/api/plugins/', ''));

beforeEach(() => { setLang('en'); panels.list = []; session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe("a plugin's panel", () => {
  it('its parts; links into the app or to https only; pictures from https or the server only', async () => {
    const w = await open();
    expect(calls[0].body).toEqual({ lang: 'en' });
    expect(w.get('h2').text()).toBe('Traktconnected');
    const items = w.findAll('.pp-item');
    expect(items[0].get('a').attributes('href')).toContain('/item/7');
    expect(items[0].get('img').attributes('src')).toContain('/library/metadata/7/thumb');
    expect(items[1].get('a').attributes('href')).toBe('https://example.com/x');
    expect(items[1].find('img').exists()).toBe(false);
    expect(items[2].find('a').exists()).toBe(false);
    // Another plugin's button only while that plugin is on.
    expect(button(w, 'Wish for it')).toBeUndefined();
  });

  it("a button: busy while it runs, its answer's counts said, the panel asked again", async () => {
    const w = await open({ 'POST /api/plugins/trakt/call/import': { matched: 40, marked: 12, rated: 3 } });
    await button(w, 'Import')!.trigger('click');
    expect(button(w, 'Importing…')).toBeDefined();
    await flushPromises();
    expect(toastState.text).toBe(' 40 found in your libraries, 12 newly marked as watched. 3 ratings set.');
    expect(actions()).toEqual(['trakt/call/panel', 'trakt/call/import', 'trakt/call/panel']);
  });

  it('a button with a question only after OK; the search sends what was typed', async () => {
    const w = await open({ 'POST /api/plugins/trakt/call/disconnect': { message: 'Disconnected', panel: { title: 'Trakt', text: 'Not connected.' } }, 'POST /api/plugins/trakt/call/find': { panel: { title: 'Found' } } });
    await button(w, 'Disconnect')!.trigger('click');
    expect(w.get('.modal').text()).toContain('Disconnect Trakt?');
    expect(actions()).toEqual(['trakt/call/panel']);
    await button(w, 'OK')!.trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Disconnected');
    expect(w.text()).toContain('Not connected.');
    w.unmount();
    const v = await open({ 'POST /api/plugins/trakt/call/find': { panel: { title: 'Found' } } });
    await v.get('.pp-search input').setValue('  heat ');
    await v.get('.pp-search').trigger('submit');
    await flushPromises();
    expect(calls.find(c => c.path.endsWith('/find'))?.body).toEqual({ lang: 'en', query: 'heat' });
    expect(v.get('h2').text()).toBe('Found');
  });

  it("another plugin's button goes to that plugin, with its arguments", async () => {
    panels.list = [{ id: 'wishlist', name: 'Wishes' }];
    const w = await open({ 'POST /api/plugins/wishlist/call/add': { message: 'Wished' } });
    await button(w, 'Wish for it')!.trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ path: '/api/plugins/wishlist/call/add', body: { lang: 'en', args: { id: 7 } } });
    expect(toastState.text).toBe('Wished');
  });

  it('a code to type in elsewhere: shown, asked about until done', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let n = 0;
    const w = await open({
      'POST /api/plugins/trakt/call/connect': { poll: { action: 'check', seconds: 5 }, code: 'AB12', link: 'https://trakt.tv/activate', message: 'Open the link' },
      'POST /api/plugins/trakt/call/check': () => (++n < 2 ? { poll: { action: 'check', seconds: 5 } } : { message: 'Connected' }),
      'POST /api/plugins/trakt/call/panel': { ...PANEL, buttons: [{ label: 'Connect', action: 'connect' }] },
    });
    await button(w, 'Connect')!.trigger('click');
    await flushPromises();
    expect(w.get('.big-code').text()).toBe('AB12');
    expect(w.text()).toContain('Waiting until the code is entered…');
    await vi.advanceTimersByTimeAsync(5000);
    await vi.advanceTimersByTimeAsync(5000);
    await flushPromises();
    expect(w.find('.big-code').exists()).toBe(false);
    expect(toastState.text).toBe('Connected');
  });

  it('leaving the page stops the asking, also when an answer comes after', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const w = await open({
      'POST /api/plugins/trakt/call/connect': { poll: { action: 'check', seconds: 5 }, code: 'AB12' },
      'POST /api/plugins/trakt/call/check': { poll: { action: 'check', seconds: 5 } },
      'POST /api/plugins/trakt/call/panel': { ...PANEL, buttons: [{ label: 'Connect', action: 'connect' }] },
    });
    await button(w, 'Connect')!.trigger('click');
    await flushPromises();
    vi.advanceTimersByTime(5000);  // the question goes out …
    w.unmount();                   // … the page is left before its answer
    await flushPromises();
    const before = actions().length;
    await vi.advanceTimersByTimeAsync(60000);
    expect(actions()).toHaveLength(before);
  });

  it('a panel that cannot be had says why under its name', async () => {
    const w = await open({ 'POST /api/plugins/trakt/call/panel': json({ error: 'The plugin is not running' }, 503) });
    expect(w.get('h2').text()).toBe('Trakt');
    expect(w.text()).toContain('The plugin is not running');
  });
});
