// Plugins (views/PluginsView.vue, owner) and a plugin's settings form (components/PluginSettings.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import PluginsView from '../src/views/PluginsView.vue';
import PluginSettings from '../src/components/PluginSettings.vue';
import { fakeServer, json, type Answer, type Call } from './server';

const plugin = (id: string, enabled: boolean, settings: Record<string, unknown> = {}, more: Record<string, unknown> = {}) =>
  ({ id, name: id.toUpperCase(), version: '1.0', author: 'Anna', description: 'Does ' + id, enabled, hooks: ['media.play'], settings, ...more });

let state: ReturnType<typeof plugin>[];
let calls: Call[];
async function open(more: Record<string, Answer> = {}) {
  state = [
    plugin('digest', true, { hour: 8, send: true, to: 'a@example.com', api_token: 'x', days: [1, 5], rules: [{ name: 'neu', min: 3 }] }, { user_panel: true, placement: 'sidebar', suggested_placement: 'sidebar' }),
    plugin('webhook', false, { url: 'http://hook' }),
  ];
  calls = fakeServer({
    'GET /api/plugins': () => ({ plugins: state, folder: '/data/plugins', errors: ['broken/plugin.json: missing id'], events: ['media.play', 'library.new'] }),
    'GET /api/plugins/log': { log: [{ at: 1764930000, plugin: 'digest', event: 'media.play', ok: false, detail: 'timeout' }] },
    'POST /api/plugins/webhook/enable': () => { state[1] = { ...state[1], enabled: true }; return {}; },
    'POST /api/plugins/digest/disable': () => { state[0] = { ...state[0], enabled: false }; return {}; },
    'PUT /api/plugins/digest/settings': {}, 'PUT /api/plugins/digest/placement': {}, 'POST /api/plugins/reload': { count: 2 }, 'DELETE /api/plugins/webhook': {},
    'GET /api/plugins/panels': { panels: [] },
    ...more,
  });
  const w = mount(PluginsView, { global: { plugins: [router], stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
const panel = (w: VueWrapper, name: string) => w.findAll('section.panel').find(s => s.find('.plugin-head b').exists() && s.get('.plugin-head b').text() === name)!;
const button = (w: VueWrapper | ReturnType<VueWrapper['get']>, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body ?? null);

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
});
afterEach(() => vi.unstubAllGlobals());

describe('the list', () => {
  it('switched on first, then off with their settings folded; errors, the log and the events', async () => {
    const w = await open();
    expect(w.findAll('h2.plugin-group').map(h => h.text())).toEqual(['Switched on · 1', 'Switched off · 1']);
    expect(panel(w, 'DIGEST').text()).toContain('v1.0by Anna');
    expect(w.get('.panel.err').text()).toBe('broken/plugin.json: missing id');
    expect(w.text()).toContain('/data/plugins');
    expect(w.findAll('table').at(-1)!.findAll('tr')[0].text()).toContain('failed');
    expect(w.findAll('code.ev').map(c => c.text())).toEqual(['media.play', 'library.new']);
    const off = panel(w, 'WEBHOOK');
    // (The part below the description: its tags, place, settings and buttons.)
    const body = (sec: ReturnType<VueWrapper['get']>) => (sec.element as HTMLElement).children[2] as HTMLElement;
    expect(body(off).style.display).toBe('none');
    await button(off, 'Settings ▾').trigger('click');
    expect(body(panel(w, 'WEBHOOK')).style.display).toBe('');
  });
  it('switching on and off, Reload says how many', async () => {
    const w = await open();
    await button(panel(w, 'WEBHOOK'), 'Switch on').trigger('click');
    await flushPromises();
    expect(w.findAll('h2.plugin-group').map(h => h.text())).toEqual(['Switched on · 2']);
    await button(panel(w, 'DIGEST'), 'Switch off').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/plugins/digest/disable')).toHaveLength(1);
    await button(w, 'Reload plugins').trigger('click');
    await flushPromises();
    expect(w.get('.toast').text()).toBe('2 plugin(s) found');
  });
  it('where its page shows; the suggested place sent as none of its own', async () => {
    const w = await open();
    const sel = panel(w, 'DIGEST').get('#pl-digest');
    expect(sel.findAll('option').map(o => o.text())).toEqual(['The left menu (a page of its own) (suggested by the plugin)', 'Settings → Account', 'Both']);
    await sel.setValue('both');
    await sel.setValue('sidebar');
    await flushPromises();
    expect(sent('PUT', '/api/plugins/digest/placement')).toEqual([{ placement: 'both' }, { placement: '' }]);
  });
  it('deleting after asking', async () => {
    const w = await open();
    await button(panel(w, 'WEBHOOK'), 'Delete').trigger('click');
    expect(sent('DELETE', '/api/plugins/webhook')).toEqual([]);
    await w.get('.modal button.danger').trigger('click');
    await flushPromises();
    expect(sent('DELETE', '/api/plugins/webhook')).toHaveLength(1);
    expect(w.get('.toast').text()).toBe('“WEBHOOK” deleted');
  });
});

describe('settings', () => {
  it('each kind as its field, sent back as it was', async () => {
    const w = await open();
    const p = panel(w, 'DIGEST');
    expect(p.get<HTMLInputElement>('#ps-hour').element.type).toBe('number');
    expect(p.get<HTMLInputElement>('#ps-send').element.checked).toBe(true);
    expect(p.get<HTMLInputElement>('#ps-api_token').element.type).toBe('password');
    expect(p.get<HTMLTextAreaElement>('#ps-days').element.value).toBe('1\n5');
    expect(p.findAll('table th').map(h => h.text())).toEqual(['Name', 'Min', '']);
    await button(p, 'Save settings').trigger('click');
    await flushPromises();
    expect(sent('PUT', '/api/plugins/digest/settings')).toEqual([{ hour: 8, send: true, to: 'a@example.com', api_token: 'x', days: [1, 5], rules: [{ name: 'neu', min: 3 }] }]);
  });
  it('changed: a number typed, a list, a new row, an empty row left out', async () => {
    const w = await open();
    const p = panel(w, 'DIGEST');
    await p.get('#ps-hour').setValue('9');
    await p.get('#ps-days').setValue('2\n\n6 ');
    await button(p, '+ Add entry').trigger('click');
    await button(p, '+ Add entry').trigger('click');
    const cells = panel(w, 'DIGEST').findAll('table tr')[2].findAll('input');
    await cells[0].setValue('alt');
    await cells[1].setValue('1');
    await button(panel(w, 'DIGEST'), 'Save settings').trigger('click');
    await flushPromises();
    expect(sent('PUT', '/api/plugins/digest/settings')[0]).toMatchObject({ hour: 9, days: [2, 6], rules: [{ name: 'neu', min: 3 }, { name: 'alt', min: 1 }] });
  });
  it('an emptied number is refused and named', async () => {
    const w = await open();
    await panel(w, 'DIGEST').get('#ps-hour').setValue('');
    await button(panel(w, 'DIGEST'), 'Save settings').trigger('click');
    await flushPromises();
    expect(w.get('.toast').text()).toBe('Hour: enter a number');
    expect(sent('PUT', '/api/plugins/digest/settings')).toEqual([]);
  });
  it('what was typed and not saved stays while another plugin is switched on', async () => {
    const w = await open();
    await panel(w, 'DIGEST').get('#ps-to').setValue('b@example.com');
    await button(panel(w, 'WEBHOOK'), 'Switch on').trigger('click');
    await flushPromises();
    expect(panel(w, 'DIGEST').get<HTMLInputElement>('#ps-to').element.value).toBe('b@example.com');
  });
  it('a refusal: the server\'s message', async () => {
    const w = await open({ 'PUT /api/plugins/digest/settings': json({ error: 'hour must be 0-23' }, 400) });
    await button(panel(w, 'DIGEST'), 'Save settings').trigger('click');
    await flushPromises();
    expect(w.get('.toast').text()).toBe('hour must be 0-23');
  });
});

describe('the settings form on its own', () => {
  const form = (settings: Record<string, unknown>, defaults?: Record<string, unknown>, choices?: Record<string, unknown>) =>
    mount(PluginSettings, { props: { settings, defaults, choices } });
  type Exposed = { value(): unknown, toggle(): void, asJson: boolean };
  it('JSON both ways, the fields drawn again from it', async () => {
    const w = form({ a: 1, nested: { x: [1, { y: 2 }] } });
    expect(w.get<HTMLTextAreaElement>('#ps-nested').element.value).toContain('"y": 2');
    (w.vm as unknown as Exposed).toggle();
    await flushPromises();
    await w.get('textarea').setValue('{"a": 2, "b": "neu"}');
    (w.vm as unknown as Exposed).toggle();
    await flushPromises();
    expect(w.get<HTMLInputElement>('#ps-b').element.value).toBe('neu');
    expect((w.vm as unknown as Exposed).value()).toEqual({ a: 2, b: 'neu' });
  });
  it('broken JSON or not an object stays in JSON with the message', async () => {
    const w = form({ a: 1 });
    (w.vm as unknown as Exposed).toggle();
    await flushPromises();
    await w.get('textarea').setValue('[1]');
    (w.vm as unknown as Exposed).toggle();
    await flushPromises();
    expect(w.get('.err').text()).toBe('Send the settings as a JSON object');
    expect(w.find('textarea').exists()).toBe(true);
  });
  it('broken JSON in one nested field names it', () => {
    const w = form({ nested: { x: 1 } });
    w.get('#ps-nested').setValue('{x');
    expect(() => (w.vm as unknown as Exposed).value()).toThrow(/^Nested: /);
  });
  it('a plugin without settings starts as JSON; an emptied table keeps its columns from the defaults', () => {
    expect(form({}).find('textarea').exists()).toBe(true);
    const w = form({ rules: [] }, { rules: [{ name: '', on: true }] });
    expect(w.findAll('th').map(h => h.text())).toEqual(['Name', 'On', '']);
  });
  it('values offered for a text box and a column', () => {
    const w = form({ lang: 'de', rules: [{ field: 'genre' }] }, undefined, { lang: ['de', { value: 'en', label: 'English' }], 'rules.field': ['genre', 'year'] });
    const lists = w.findAll('datalist');
    expect(lists.map(l => l.findAll('option').map(o => o.attributes('value')))).toEqual([['de', 'en'], ['genre', 'year']]);
    expect(w.get('#ps-lang').attributes('list')).toBe(lists[0].attributes('id'));
  });
});
