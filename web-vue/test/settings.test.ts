// Settings (views/SettingsView.vue): the tabs, the owner's extra tab, the search over the settings.
import settingsSrc from '../src/views/SettingsView.vue?raw';
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { panels } from '../src/plugins';
import { router } from '../src/router';
import SettingsView from '../src/views/SettingsView.vue';
import { fakeServer } from './server';

const stub = (name: string) => ({ template: `<div class="panel-${name}"></div>` });
const global = {
  plugins: [router],
  stubs: {
    AccountPanel: stub('account'), PlaybackPanel: stub('playback'), DevicesPanel: stub('devices'), TraktPanel: stub('trakt'), FeedPanel: stub('feed'), WebhooksPanel: stub('webhooks'),
    PluginPanel: { props: ['id', 'name'], template: '<div class="plugin-panel">{{ name }}</div>' },
    PluginHits: { props: ['plugins'], template: '<div class="plugin-hits">{{ plugins.length }}</div>' },
  },
};
let w: VueWrapper | null = null;
function open(tab?: string) { w = mount(SettingsView, { props: { tab }, global }); return w; }
const tabs = (w: VueWrapper) => w.findAll('nav.tabs button').map(b => b.text());
const shown = (w: VueWrapper) => w.find('[class^=panel-]').exists() ? w.get('[class^=panel-]').classes()[0] : '';

beforeEach(() => {
  setLang('en');
  fakeServer({ 'GET /api/plugins': { plugins: [] } });
  session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
  panels.list = [];
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('settings', () => {
  it('a tab each; the webhooks and the server settings only for the owner', () => {
    let w = open();
    expect(tabs(w)).toEqual(['Account', 'Playback', 'Devices', 'Trakt', 'Watchlist feed']);
    expect(w.find('.admin-link').exists()).toBe(false);
    w.unmount();
    session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
    w = open('webhooks');
    expect(tabs(w)).toContain('Webhooks');
    expect(shown(w)).toBe('panel-webhooks');
    expect(w.get('.admin-link').attributes('href')).toContain('/server');
  });

  it('the tab of the address; one unknown (or not for this person) is the account', () => {
    expect(shown(open('devices'))).toBe('panel-devices');
    w!.unmount();
    expect(shown(open('webhooks'))).toBe('panel-account');
    w!.unmount();
    expect(shown(open('nonsense'))).toBe('panel-account');
  });

  it("the plugins' panels under the account", () => {
    panels.list = [{ id: 'wrapped', name: 'Wrapped', settings: true }, { id: 'side', name: 'Side', sidebar: true }];
    const w = open();
    expect(w.findAll('.plugin-panel').map(p => p.text())).toEqual(['Wrapped']);
  });

  it('the search finds a setting in either language and leads to its tab', async () => {
    const w = open();
    await w.get('input.set-search').setValue('subtitle');
    const hits = w.findAll('.set-found a.li').map(a => [a.get('b').text(), a.get('.dim').text()]);
    expect(hits).toContainEqual(['Subtitle size', 'Playback']);
    expect(hits.every(([, tab]) => tab === 'Playback')).toBe(true);
    expect(shown(w)).toBe('');
    setLang('de');
    await w.get('input.set-search').setValue('Untertitel');
    expect(w.findAll('.set-found a.li').length).toBeGreaterThan(3);
    setLang('en');
    await w.get('input.set-search').setValue('webhooks');
    expect(w.text()).toContain('No setting matches “webhooks”.');  // not for this person
    await w.get('input.set-search').setValue('trakt');
    await w.get('.set-found a.li').trigger('click');
    await flushPromises();
    expect((w.get('input.set-search').element as HTMLInputElement).value).toBe('');
  });

  it("the owner's search finds the server's settings too", async () => {
    session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
    const w = open();
    await w.get('input.set-search').setValue('transcod');
    expect(w.findAll('h2').map(h => h.text())).toContain('Server settings');
    expect(w.findAll('.set-found a.li').some(a => (a.attributes('href') || '').includes('/server/'))).toBe(true);
  });

  it('every name the search knows is a setting on its tab', () => {
    const src = settingsSrc;
    const files = import.meta.glob<string>('../src/components/settings/*.vue', { query: '?raw', import: 'default', eager: true });
    const holds = src.slice(src.indexOf('const HOLDS'), src.indexOf('};', src.indexOf('const HOLDS')));
    const panelOf: Record<string, string> = { account: 'AccountPanel', playback: 'PlaybackPanel', devices: 'DevicesPanel', trakt: 'TraktPanel', feed: 'FeedPanel', webhooks: 'WebhooksPanel' };
    const missing: string[] = [];
    for (const m of holds.matchAll(/(\w+): \[([\s\S]*?)\]/g)) {
      const panel = files[`../src/components/settings/${panelOf[m[1]]}.vue`];
      for (const [, name] of m[2].matchAll(/'([^']*)'/g)) if (!panel.includes(name)) missing.push(`${m[1]}: ${name}`);
    }
    expect(missing).toEqual([]);
  });
});
