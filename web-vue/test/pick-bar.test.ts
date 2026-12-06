// The bar for the titles selected in a grid (components/PickBar.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { queue } from '../src/queue';
import { router } from '../src/router';
import { toastRun, toastState } from '../src/toast';
import PickBar from '../src/components/PickBar.vue';
import { fakeServer, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = {
  plugins: [router],
  stubs: { teleport: true, EditDetails: true, BulkEdit: true,
    AskDialog: { emits: ['done'], template: '<div class="ask"><button class="ok" @click="$emit(\'done\', \'Neu\')">ok</button></div>' } },
};
const HEAT = { id: 11, type: 'movie', title: 'Heat', year: 1995, watchlist: true } as Item;
const RONIN = { id: 12, type: 'movie', title: 'Ronin', viewCount: 1 } as Item;
const LOST = { id: 30, type: 'show', title: 'Lost', leafCount: 2, viewedLeafCount: 0 } as Item;
async function open(items: Item[], props: Record<string, unknown> = {}, routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /playlists': { MediaContainer: { Metadata: [{ id: 5, title: 'Abends' }] } }, 'POST /:/scrobble': {}, 'POST /:/unscrobble': {}, 'POST /api/watchlist': { changed: 1 }, ...routes });
  const changed = vi.fn();
  w = mount(PickBar, { props: { items, changed, ...props }, global });
  await flushPromises();
  return { w, changed };
}
const button = (w: VueWrapper, text: string) => w.findAll('button').find(b => b.text() === text)!;
const posts = (path: string) => calls.filter(c => c.method === 'POST' && c.path.startsWith(path)).map(c => c.path + (c.body ? ' ' + JSON.stringify(c.body) : ''));

beforeEach(async () => { setLang('en'); queue.items = []; session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; await router.push('/'); });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('the bar', () => {
  it('how many; "Remove from playlist" only where the titles can be taken out', async () => {
    let { w } = await open([HEAT, RONIN]);
    expect(w.get('b').text()).toBe('2 selected');
    expect(w.findAll('button').map(b => b.text())).not.toContain('Remove from playlist');
    w.unmount();
    const takeOut = vi.fn(async () => {});
    ({ w } = await open([HEAT], { takeOut }));
    await button(w, 'Remove from playlist').trigger('click');
    await flushPromises();
    expect(takeOut).toHaveBeenCalledWith([HEAT]);
    expect(toastState.text).toBe('1 removed from the playlist');
    expect(w.emitted('clear')).toHaveLength(1);
  });

  it('watched, and "Undo" puts back only those that changed, the watchlist too', async () => {
    const { w, changed } = await open([HEAT, RONIN]);
    await button(w, 'Mark watched').trigger('click');
    await flushPromises();
    expect(posts('/:/')).toEqual(['/:/scrobble?key=11,12']);
    expect(changed).toHaveBeenCalledWith([11, 12]);
    expect(toastState.text).toBe('2 marked as watched');
    toastRun();
    await flushPromises();
    expect(posts('/:/').at(-1)).toBe('/:/unscrobble?key=11');
    expect(posts('/api/watchlist')).toEqual(['/api/watchlist {"ids":[11],"watchlist":true}']);
    expect(changed).toHaveBeenLastCalledWith([11]);
  });

  it('no "Undo" when one was half watched, which it could not bring back', async () => {
    const { w } = await open([{ ...HEAT, viewOffset: 60_000 } as Item]);
    await button(w, 'Mark watched').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Marked as watched');
    expect(toastState.action).toBeNull();
  });

  it('▶ plays every episode of a show, in order', async () => {
    const { w } = await open([HEAT, LOST], {}, { 'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [{ id: 31, type: 'episode', title: 'Pilot' }, { id: 32, type: 'episode', title: 'Gone', missing: true }, { id: 33, type: 'episode', title: 'Two' }] } } });
    await button(w, '▶ Play').trigger('click');
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('11'));
    expect(queue.items.map(i => i.id)).toEqual([31, 33]);
  });

  it('to a playlist, or a new one with them', async () => {
    const { w } = await open([HEAT, RONIN], {}, { 'POST /playlists/5/items': { added: 0 }, 'POST /playlists': { id: 6 } });
    await w.get('select').setValue('5');
    await flushPromises();
    expect(posts('/playlists/5')).toEqual(['/playlists/5/items {"ids":[11,12]}']);
    expect(toastState.text).toBe('Already in that playlist');
    expect((w.get('select').element as HTMLSelectElement).value).toBe('');
    await w.get('select').setValue('new');
    await w.get('.ask .ok').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.body).toEqual({ title: 'Neu', kind: 'manual', ids: [11, 12] });
    expect(toastState.text).toBe('Added to Neu');
  });

  it('merging: only titles of one kind; the one picked stays first', async () => {
    let { w, changed } = await open([HEAT, LOST]);
    await button(w, '⋯').trigger('click');
    expect(w.findAll('.menu-row').map(b => b.text())).not.toContain('Merge into one…');
    w.unmount();
    ({ w, changed } = await open([HEAT, RONIN], {}, { 'POST /api/merge': { merged: 1 } }));
    await button(w, '⋯').trigger('click');
    await button(w, 'Merge into one…').trigger('click');
    await w.findAll('input[type=radio]')[1].setValue(true);
    await button(w, 'Merge').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.body).toEqual({ ids: [12, 11] });
    expect(toastState.text).toBe('2 merged into one');
    expect(changed).toHaveBeenCalledWith([]);
  });

  it('someone else gets no owner tools', async () => {
    session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
    const { w } = await open([HEAT, RONIN]);
    expect(w.findAll('button').map(b => b.text())).not.toContain('Edit');
    await button(w, '⋯').trigger('click');
    expect(w.findAll('.menu-row').map(b => b.text())).toEqual(['Shuffle', 'Add to queue', 'Select all']);
  });
});
