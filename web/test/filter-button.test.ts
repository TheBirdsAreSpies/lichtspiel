// A library's "Filter" button and panel (components/FilterButton.vue), and the small pages (link, a plugin's
// page, not found).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { panels } from '../src/plugins';
import { router } from '../src/router';
import FilterButton from '../src/components/FilterButton.vue';
import LinkView from '../src/views/LinkView.vue';
import NotFoundView from '../src/views/NotFoundView.vue';
import PluginPageView from '../src/views/PluginPageView.vue';
import { fakeServer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
let n = 0;
const KINDS = { MediaContainer: { Filter: [
  { filter: 'genre', type: 'string' }, { filter: 'unwatched', type: 'boolean', count: 12 }, { filter: 'actor', type: 'string' },
  { filter: 'video_resolution', type: 'string' }, { filter: 'size', type: 'integer', advanced: true },
] } };
const GENRES = { MediaContainer: { Filter: [{ filter: 'genre', values: [{ value: 'Drama', count: 40 }, { value: 'Krimi', count: 9 }, { value: 'Komödie', count: 7 }] }] } };
const ACTORS = { MediaContainer: { Filter: [{ filter: 'actor', values: Array.from({ length: 320 }, (_, i) => ({ value: 'Actor ' + i, count: 1 })) }] } };
async function open(active: Record<string, string> = {}, more: Record<string, unknown> = {}) {
  const url = `/library/sections/${++n}/filters`;
  calls = fakeServer({ ['GET ' + url]: (c: Call) => (c.path.includes('filter=actor') ? ACTORS : c.path.includes('filter=') ? GENRES : KINDS) });
  w = mount(FilterButton, { props: { url, active, rememberKey: 'fk', ...more }, global: { stubs: { Icon: true } }, attachTo: document.body });
  await w.get('.fbtn').trigger('click');
  await flushPromises();
  return w;
}
const kinds = (w: VueWrapper) => w.findAll('.fp-item').map(b => b.get('span').text());
const vals = (w: VueWrapper) => w.findAll('.fp-val span').map(s => s.text());

beforeEach(() => { setLang('en'); localStorage.clear(); session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('the filter panel', () => {
  it('the states first, then the main kinds, then the rest; no advanced ones; the genres shown', async () => {
    const w = await open();
    expect(kinds(w)).toEqual(['Unwatched', 'Genre', 'Actor', 'Resolution']);
    expect(w.findAll('hr')).toHaveLength(2);
    expect(vals(w)).toEqual(['Drama', 'Krimi', 'Komödie']);
    expect(calls.map(c => c.path)).toContain(`/library/sections/${n}/filters?values=0`);
  });

  it('a value put on, and off again when chosen once more; a state switches at once', async () => {
    let w = await open();
    await w.findAll('.fp-val')[1].trigger('click');
    expect(w.emitted('set')).toEqual([['genre', 'Krimi']]);
    await w.findAll('.fp-item')[0].trigger('click');
    expect(w.emitted('set')!.at(-1)).toEqual(['unwatched', 'true']);
    w.unmount();
    w = await open({ genre: 'Krimi', unwatched: 'true' });
    expect(w.get('.fbtn').text()).toBe('Filter (2)');
    expect(w.get('.fp-val.on').text()).toContain('Krimi');
    await w.findAll('.fp-val')[1].trigger('click');
    await w.findAll('.fp-item')[0].trigger('click');
    expect(w.emitted('set')).toEqual([['genre', ''], ['unwatched', '']]);
  });

  it('another kind: its values asked for then, searched, at most 300 and how many more; kept for next time', async () => {
    let w = await open();
    await w.findAll('.fp-item')[2].trigger('click');
    await flushPromises();
    expect(vals(w)).toHaveLength(300);
    expect(w.text()).toContain('20 more — type to narrow down');
    await w.get('.fp-right input').setValue('actor 31');
    expect(vals(w)).toEqual(['Actor 31', 'Actor 310', 'Actor 311', 'Actor 312', 'Actor 313', 'Actor 314', 'Actor 315', 'Actor 316', 'Actor 317', 'Actor 318', 'Actor 319']);
    await w.get('.fp-right input').setValue('nobody');
    expect(w.text()).toContain('None found');
    expect(localStorage.getItem('fk')).toBe('actor');
    w.unmount();
    w = await open();
    expect(w.get('.fp-item.cur').text()).toContain('Actor');
  });

  it('"Advanced filters…" with how many rules; Escape and a click outside close it', async () => {
    const w = await open({}, { advanced: 2 });
    expect(w.get('.fbtn').text()).toBe('Filter (1)');
    const adv = w.findAll('.fp-item').at(-1)!;
    expect(adv.text()).toBe('Advanced filters…2');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(w.find('.fpanel').exists()).toBe(false);
    await w.get('.fbtn').trigger('click');
    await flushPromises();
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    await flushPromises();
    expect(w.find('.fpanel').exists()).toBe(false);
    await w.get('.fbtn').trigger('click');
    await flushPromises();
    await w.findAll('.fp-item').at(-1)!.trigger('click');
    expect(w.emitted('advanced')).toHaveLength(1);
    expect(w.find('.fpanel').exists()).toBe(false);
  });
});

describe('small pages', () => {
  it('not found leads home', () => {
    w = mount(NotFoundView, { global: { plugins: [router] } });
    expect(w.text()).toContain('Page not found.');
    expect(w.get('a').attributes('href')).toContain('/');
  });

  it("the link page hands the code to the form", () => {
    w = mount(LinkView, { props: { code: 'K7Q2' }, global: { stubs: { LinkForm: { props: ['code'], template: '<p class="lf">{{ code }}</p>' } } } });
    expect(w.get('.lf').text()).toBe('K7Q2');
  });

  it("a plugin's page; one switched off says so once the list is there", () => {
    panels.list = [{ id: 'wrapped', name: 'Wrapped', sidebar: true }];
    panels.loaded = true;
    const global = { stubs: { PluginPanel: { props: ['id', 'name'], template: '<div class="pp">{{ name }}</div>' } } };
    w = mount(PluginPageView, { props: { id: 'wrapped' }, global });
    expect(w.get('.pp').text()).toBe('Wrapped');
    w.unmount();
    w = mount(PluginPageView, { props: { id: 'gone' }, global });
    expect(w.text()).toContain('This plugin is switched off or not shown to you.');
    w.unmount();
    panels.loaded = false;
    w = mount(PluginPageView, { props: { id: 'gone' }, global });
    expect(w.text()).toBe('');
  });
});
