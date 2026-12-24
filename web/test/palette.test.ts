// The command palette and the frame's keys (components/CommandPalette.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import CommandPalette from '../src/components/CommandPalette.vue';
import { fakeServer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { plugins: [router], stubs: { teleport: true, Icon: true } };
const key = (k: string, x: KeyboardEventInit = {}, target: EventTarget = document.body) => target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...x }));
const labels = (w: VueWrapper) => w.findAll('.cmdk-list li .cmdk-t').map(l => l.text());
async function open() {
  calls = fakeServer({ 'POST /api/me/prefs': {}, 'GET /hubs/search': { MediaContainer: { Metadata: [{ id: 7, type: 'movie', title: 'Heat', year: 1995 }, { id: 8, type: 'episode', title: 'Heat Wave', grandparentTitle: 'Castle' }] } } });
  w = mount(CommandPalette, { global, attachTo: document.body });
  key('k', { ctrlKey: true });
  await flushPromises();
  return w;
}

beforeEach(async () => {
  setLang('en');
  session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
  session.sections = [];
  await router.push('/');
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML = ''; });

describe('the command palette', () => {
  it('Ctrl+K opens it with the pages; the owner gets the server pages too', async () => {
    let w = await open();
    expect(labels(w)).toContain('Watchlist');
    expect(labels(w)).not.toContain('Dashboard');
    w.unmount();
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    w = await open();
    expect(labels(w)).toContain('Dashboard');
  });

  it('every word typed counts, in any order, case and accents left aside', async () => {
    const w = await open();
    await w.get('input').setValue('DARK apPEARANCE');
    expect(labels(w)).toEqual(['Appearance: Dark', 'Search for “DARK apPEARANCE”']);
    await w.get('input').setValue('colour accent viölet');
    expect(labels(w)[0]).toBe('Accent color: Violet');
  });

  it('arrows choose (round the end), Enter runs it and closes', async () => {
    const w = await open();
    await w.get('input').setValue('watched posters');
    expect(labels(w)).toEqual(['Watched posters in black and white', 'Do not darken watched posters', 'Search for “watched posters”']);
    await w.get('input').trigger('keydown', { key: 'ArrowUp' });
    expect(w.get('li.on').text()).toContain('Search for');
    await w.get('input').trigger('keydown', { key: 'ArrowDown' });
    await w.get('input').trigger('keydown', { key: 'Enter' });
    await flushPromises();
    expect(w.find('.cmdk').exists()).toBe(false);
    expect(calls.find(c => c.path === '/api/me/prefs')?.body).toEqual({ watchedGray: '1' });
    expect(toastState.text).toBe('Watched posters are in black and white');
  });

  it('titles from the search a moment after typing; one opens its page; the last row searches', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const w = await open();
    await w.get('input').setValue('he');
    await w.get('input').setValue('heat');
    await vi.advanceTimersByTimeAsync(250);
    await flushPromises();
    expect(calls.filter(c => c.path.startsWith('/hubs/search')).map(c => c.path)).toEqual(['/hubs/search?query=heat']);
    expect(w.findAll('.cmdk-list li').map(l => [l.get('.cmdk-t').text(), l.find('.cmdk-h').text()]).slice(-3)).toEqual([['Heat', 'Movie · 1995'], ['Heat Wave', 'Episode · Castle'], ['Search for “heat”', 'Search']]);
    await w.findAll('.cmdk-list li').at(-3)!.trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/item/7'));
  });

  it('Esc and Ctrl+K again close it', async () => {
    const w = await open();
    await w.get('input').trigger('keydown', { key: 'Escape' });
    expect(w.find('.cmdk').exists()).toBe(false);
    key('k', { metaKey: true });
    await flushPromises();
    expect(w.find('.cmdk').exists()).toBe(true);
    key('k', { ctrlKey: true });
    await flushPromises();
    expect(w.find('.cmdk').exists()).toBe(false);
  });
});

describe("the frame's keys", () => {
  it('"g" then a letter goes to a page; "?" lists the keys', async () => {
    calls = fakeServer({});
    w = mount(CommandPalette, { global, attachTo: document.body });
    key('g'); key('w');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/watchlist'));
    key('?');
    await flushPromises();
    expect(w.get('.cmdk-keys').text()).toContain('g pGo to Playlists');
  });

  it('nothing while typing in a field or signed out', async () => {
    calls = fakeServer({});
    w = mount(CommandPalette, { global, attachTo: document.body });
    const field = document.createElement('input');
    document.body.appendChild(field);
    key('g', {}, field); key('w', {}, field);
    key('?', {}, field);
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/');
    expect(w.find('.cmdk-keys').exists()).toBe(false);
    session.me = null;
    key('k', { ctrlKey: true });
    await flushPromises();
    expect(w.find('.cmdk').exists()).toBe(false);
  });
});
