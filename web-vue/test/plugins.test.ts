// Plugins (views/PluginsView.vue, owner) and a plugin's settings form (components/PluginSettings.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import PluginsView from '../src/views/PluginsView.vue';
import PluginSettings from '../src/components/PluginSettings.vue';
import { fakeServer, json, settle, type Answer, type Call } from './server';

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

describe('uploading a plugin', () => {
  // Chooses `file` in the upload button.
  async function choose(w: VueWrapper, file: File) {
    const input = w.get<HTMLInputElement>('input[type=file]');
    Object.defineProperty(input.element, 'files', { value: [file], configurable: true });
    await input.trigger('change');
    await settle();
  }
  const zip = (bytes = 'PK') => new File([bytes], 'plugin.zip', { type: 'application/zip' });

  it('a new one installed, switched on or to be switched on below', async () => {
    let enabled = false;
    const w = await open({ 'POST /api/plugins/upload': () => ({ name: 'Digest', version: '2.0', enabled }) });
    await choose(w, zip());
    expect(sent('POST', '/api/plugins/upload')).toEqual([{ data: btoa('PK') }]);
    expect(w.get('.toast').text()).toBe('“Digest” installed. Switch it on below.');
    expect(w.text()).not.toContain('Installing…');
    enabled = true;
    await choose(w, zip());
    expect(w.get('.toast').text()).toBe('“Digest” installed.');
    // The list is read again after each.
    expect(calls.filter(c => c.path === '/api/plugins')).toHaveLength(3);
  });
  it('one that is there already is replaced only after asking', async () => {
    const w = await open({
      'POST /api/plugins/upload': (c: Call) => (c.body as { replace?: boolean }).replace
        ? { name: 'Digest', version: '2.0', replaced: true }
        : json({ error: 'exists', exists: true, name: 'Digest', version: '1.0' }, 409),
    });
    await choose(w, zip());
    expect(w.get('.modal').text()).toContain('“Digest v1.0” is installed already.');
    await button(w.get('.modal'), 'Cancel').trigger('click');
    expect(w.find('.modal').exists()).toBe(false);
    await choose(w, zip());
    await button(w.get('.modal'), 'Replace').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/plugins/upload')).toEqual([{ data: btoa('PK') }, { data: btoa('PK') }, { data: btoa('PK'), replace: true }]);
    expect(w.get('.toast').text()).toBe('“Digest” replaced with version 2.0.');
  });
  it('a zip too big is not sent; a refusal is said; nothing chosen does nothing', async () => {
    const w = await open({ 'POST /api/plugins/upload': json({ error: 'No plugin.json in the zip' }, 400) });
    const big = zip();
    Object.defineProperty(big, 'size', { value: 36 * 1024 * 1024 });
    await choose(w, big);
    expect(w.get('.toast').text()).toBe('The zip is too big (at most 35 MB).');
    expect(sent('POST', '/api/plugins/upload')).toEqual([]);
    await choose(w, zip());
    expect(w.get('.toast').text()).toBe('No plugin.json in the zip');
    const input = w.get<HTMLInputElement>('input[type=file]');
    Object.defineProperty(input.element, 'files', { value: [], configurable: true });
    await input.trigger('change');
    await settle();
    expect(sent('POST', '/api/plugins/upload')).toHaveLength(1);
  });
});

describe('when something fails', () => {
  it('the list not readable is said', async () => {
    const w = await open({ 'GET /api/plugins/log': json({ error: 'Plugins are switched off' }, 503) });
    expect(w.get('p.err').text()).toBe('Plugins are switched off');
  });
  it('switching, the place, reloading and deleting refused say why', async () => {
    const no = json({ error: 'Not now' }, 409);
    const w = await open({ 'POST /api/plugins/webhook/enable': no, 'PUT /api/plugins/digest/placement': no, 'POST /api/plugins/reload': no, 'DELETE /api/plugins/webhook': no });
    const toasts: string[] = [];
    const step = async (act: () => Promise<unknown>) => { await act(); await flushPromises(); toasts.push(w.get('.toast').text()); };
    await step(() => button(panel(w, 'WEBHOOK'), 'Switch on').trigger('click'));
    await step(() => panel(w, 'DIGEST').get('#pl-digest').setValue('both'));
    await step(() => button(w, 'Reload plugins').trigger('click'));
    await step(async () => { await button(panel(w, 'WEBHOOK'), 'Delete').trigger('click'); await w.get('.modal button.danger').trigger('click'); });
    expect(toasts).toEqual(['Not now', 'Not now', 'Not now', 'Not now']);
    expect(w.findAll('h2.plugin-group').map(h => h.text())).toEqual(['Switched on · 1', 'Switched off · 1']);
  });
  it('a delete cancelled sends nothing; a message goes after a while', async () => {
    vi.useFakeTimers();
    try {
      const w = await open();
      await button(panel(w, 'WEBHOOK'), 'Delete').trigger('click');
      await button(w.get('.modal'), 'Cancel').trigger('click');
      expect(w.find('.modal').exists()).toBe(false);
      expect(sent('DELETE', '/api/plugins/webhook')).toEqual([]);
      await button(w, 'Reload plugins').trigger('click');
      await flushPromises();
      expect(w.find('.toast').exists()).toBe(true);
      vi.advanceTimersByTime(5000);
      await flushPromises();
      expect(w.find('.toast').exists()).toBe(false);
    } finally { vi.useRealTimers(); }
  });
  it('none installed and nothing done yet', async () => {
    const w = await open({ 'GET /api/plugins': { plugins: [], folder: '/data/plugins', errors: [], events: [] }, 'GET /api/plugins/log': { log: [] } });
    expect(w.get('.empty').text()).toBe('No plugins installed yet.');
    expect(w.text()).toContain('Nothing yet.');
    expect(w.find('.panel.err').exists()).toBe(false);
  });
});

describe('a plugin\'s settings as JSON', () => {
  it('the button switches the form and back', async () => {
    const w = await open();
    await button(panel(w, 'DIGEST'), 'Edit as JSON').trigger('click');
    expect(panel(w, 'DIGEST').find('textarea.json, textarea').exists()).toBe(true);
    expect(button(panel(w, 'DIGEST'), 'Edit as fields')).toBeTruthy();
    await button(panel(w, 'DIGEST'), 'Edit as fields').trigger('click');
    expect(panel(w, 'DIGEST').find('#ps-hour').exists()).toBe(true);
  });
});
