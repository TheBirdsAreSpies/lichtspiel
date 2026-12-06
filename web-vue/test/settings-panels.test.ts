// Settings → Devices, Watchlist feed, Webhooks (components/settings/*Panel.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import DevicesPanel from '../src/components/settings/DevicesPanel.vue';
import FeedPanel from '../src/components/settings/FeedPanel.vue';
import WebhooksPanel from '../src/components/settings/WebhooksPanel.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { stubs: { teleport: true, LinkForm: { template: '<div class="link-form"></div>' } } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
async function open(c: object, routes: Record<string, Answer>) {
  calls = fakeServer(routes);
  w = mount(c as never, { global });
  await flushPromises();
  return w;
}

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('devices', () => {
  const TOKENS = { tokens: [
    { id: 'a', device: 'Firefox (Windows)', created_at: 100, last_used: 500, last_ip: '10.0.0.2' },
    { id: 'b/c', device: 'Lichtspiel (Android)', last_device: 'Lichtspiel (Fire TV)', created_at: 300, last_used: 900, current: false },
    { id: 'd', created_at: 1000, current: true },
  ] };

  it('the one used last first; this one cannot be signed out; another one after asking', async () => {
    let list = TOKENS;
    const w = await open(DevicesPanel, { 'GET /api/tokens': () => list, 'DELETE /api/tokens/b%2Fc': {}, 'GET /api/app': { ready: true, version: '1.4', size: 31_457_280, url: 'http://kino/app.apk', repo: 'x/y' } });
    expect(w.findAll('.device b').map(b => b.text())).toEqual(['Web app', 'Lichtspiel (Fire TV)', 'Firefox (Windows)']);
    expect(w.findAll('.device')[0].text()).toContain('this device');
    expect(w.findAll('.device')[0].find('button').exists()).toBe(false);
    expect(w.findAll('.device')[1].text()).toContain('Lichtspiel (Android)');
    expect(w.findAll('.device')[2].text()).toContain('10.0.0.2');
    await w.findAll('.device')[1].get('button').trigger('click');
    expect(w.get('.modal').text()).toContain('Lichtspiel (Fire TV)');
    list = { tokens: [TOKENS.tokens[0], TOKENS.tokens[2]] };
    await button(w, 'Sign out').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/tokens/b%2Fc')).toBe(true);
    expect(w.findAll('.device')).toHaveLength(2);
    // The app: its version and size, the GitHub releases for iPhones.
    expect(w.text()).toContain('Version 1.4 · 30 MB');
    expect(w.find('a[href="https://github.com/x/y/releases/latest"]').exists()).toBe(true);
  });

  it('while the server fetches the app it looks again, and stops once the page is left', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const w = await open(DevicesPanel, { 'GET /api/tokens': TOKENS, 'GET /api/app': { ready: false, fetching: true } });
    expect(w.text()).toContain('The server is fetching the app from GitHub');
    await vi.advanceTimersByTimeAsync(3000);
    expect(calls.filter(c => c.path === '/api/app')).toHaveLength(2);
    w.unmount();
    await vi.advanceTimersByTimeAsync(30000);
    expect(calls.filter(c => c.path === '/api/app')).toHaveLength(2);
  });

  it('an app that cannot be had says why; a server without it shows nothing', async () => {
    let w = await open(DevicesPanel, { 'GET /api/tokens': TOKENS, 'GET /api/app': { ready: false, error: 'no release' } });
    expect(w.text()).toContain('The app is not available yet: no release');
    w.unmount();
    w = await open(DevicesPanel, { 'GET /api/tokens': json({ error: 'Signed out' }, 500) });
    expect(w.get('.err').text()).toBe('Signed out');
    expect(w.text()).not.toContain('The app');
  });
});

describe('the watchlist feed', () => {
  it('switched on, its address copied, a new one after asking, switched off', async () => {
    const writeText = vi.fn(async () => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    const w = await open(FeedPanel, {
      'GET /api/rss': { enabled: false },
      'POST /api/rss': (c: Call) => ((c.body as { enabled?: boolean }).enabled === false ? { enabled: false } : { enabled: true, url: (c.body as { regenerate?: boolean }).regenerate ? 'https://k/rss?key=2' : 'https://k/rss?key=1' }),
    });
    await button(w, 'Switch on').trigger('click');
    await flushPromises();
    expect((w.get('input').element as HTMLInputElement).value).toBe('https://k/rss?key=1');
    await button(w, 'Copy link').trigger('click');
    await flushPromises();
    expect(writeText).toHaveBeenCalledWith('https://k/rss?key=1');
    expect(w.text()).toContain('Link copied');
    await button(w, 'New address').trigger('click');
    expect(w.get('.modal').text()).toContain('The old one stops working.');
    await button(w, 'New address').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.body).toEqual({ regenerate: true });
    expect((w.get('input').element as HTMLInputElement).value).toBe('https://k/rss?key=2');
    expect(w.text()).toContain('Copy link');  // not "copied" for the new one
    await button(w, 'Switch off').trigger('click');
    await flushPromises();
    expect(w.find('input').exists()).toBe(false);
  });
});

describe('webhooks', () => {
  const PLUGIN = { plugins: [{ id: 'webhook-notify', enabled: true, settings: { urls: ['https://a/hook', 'https://b/hook'], events: ['playback.started'], discord_style: true } }] };

  it('the settings in plain words, saved; a test message', async () => {
    const w = await open(WebhooksPanel, { 'GET /api/plugins': PLUGIN, 'PUT /api/plugins/webhook-notify/settings': {}, 'POST /api/plugins/webhook-notify/call/test': {} });
    expect((w.get('#wh-urls').element as HTMLTextAreaElement).value).toBe('https://a/hook\nhttps://b/hook');
    await w.get('#wh-urls').setValue(' https://a/hook \n\n https://c/hook ');
    await w.find('input[value="user.joined"]').setValue(true);
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PUT')?.body).toEqual({ urls: ['https://a/hook', 'https://c/hook'], events: ['playback.started', 'user.joined'], discord_style: true });
    expect(toastState.text).toBe('Saved');
    await button(w, 'Send a test message').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/plugins/webhook-notify/call/test');
    expect(toastState.text).toBe('Test message sent');
  });

  it("the plugin's answer to a test that failed is said", async () => {
    const w = await open(WebhooksPanel, { 'GET /api/plugins': PLUGIN, 'PUT /api/plugins/webhook-notify/settings': {}, 'POST /api/plugins/webhook-notify/call/test': { error: 'https://a/hook answered 404' } });
    await button(w, 'Send a test message').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('https://a/hook answered 404');
  });

  it('switched off; a switch the server refused goes back', async () => {
    let w = await open(WebhooksPanel, { 'GET /api/plugins': PLUGIN, 'POST /api/plugins/webhook-notify/disable': {} });
    const box = () => w.get('input[type=checkbox]').element as HTMLInputElement;
    await w.get('input[type=checkbox]').setValue(false);
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/plugins/webhook-notify/disable');
    expect(box().checked).toBe(false);
    w.unmount();
    w = await open(WebhooksPanel, { 'GET /api/plugins': PLUGIN, 'POST /api/plugins/webhook-notify/disable': json({ error: 'The plugin cannot be stopped' }, 500) });
    await w.get('input[type=checkbox]').setValue(false);
    await flushPromises();
    expect(toastState.text).toBe('The plugin cannot be stopped');
    expect(box().checked).toBe(true);
  });

  it('the plugin not installed', async () => {
    const w = await open(WebhooksPanel, { 'GET /api/plugins': { plugins: [] } });
    expect(w.text()).toContain('The “Webhook notify” plugin is not installed.');
  });
});
