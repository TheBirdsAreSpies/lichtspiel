// A smart playlist's rules (components/SmartEditor.vue): the preview, values, saving new and old lists.
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Playlist } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import SmartEditor from '../src/components/SmartEditor.vue';
import { fakeServer, type Call } from './server';

const FILTERS = {
  fields: [{ field: 'kind', label: 'Kind', type: 'text' }, { field: 'genre', label: 'Genre', type: 'text' }, { field: 'year', label: 'Year', type: 'number' },
    { field: 'unwatched', label: 'Unwatched', type: 'bool' }, { field: 'added_at', label: 'Added', type: 'date' }, { field: 'title', label: 'Title', type: 'sort' }],
  operators: ['is', 'is_not', 'contains', 'gt', 'lt', 'between', 'in', 'in_last_days'].map(op => ({ op, label: op })),
};
const hits = (n: number) => ({ MediaContainer: { totalSize: n, Metadata: [{ id: 1, type: 'movie', title: 'Heat' }, { id: 2, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 2 }] } });

let calls: Call[];
async function open(pl?: Playlist) {
  calls = fakeServer({ 'GET /api/filters': FILTERS, 'POST /playlists/preview': hits(8), 'POST /playlists': { MediaContainer: { Metadata: [{ id: 77 }] } }, 'PUT /playlists/5': {} });
  const w = mount(SmartEditor, { props: { pl }, global: { plugins: [router], stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
type W = Awaited<ReturnType<typeof open>>;
/** The query of the last preview, once the editor has waited for the typing to stop. */
const previewed = async () => {
  await vi.waitFor(() => expect(calls.some(c => c.path === '/playlists/preview')).toBe(true));
  await new Promise(r => setTimeout(r, 300));
  return (calls.filter(c => c.path === '/playlists/preview').at(-1)!.body as { query: { rules: unknown[] } }).query;
};
const rule = (w: W, i: number) => w.findAll('.rule')[i];
const addRule = (w: W) => w.findAll('.rules > button').at(-1)!.trigger('click');
const save = async (w: W) => { await w.get('.actions button.primary').trigger('click'); await flushPromises(); };

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => vi.unstubAllGlobals());

describe('the preview', () => {
  it('says how many match and names the first', async () => {
    const w = await open();
    expect(await previewed()).toMatchObject({ match_all: true, rules: [{ field: 'kind', op: 'is', value: 'movie' }] });
    await vi.waitFor(() => expect(w.find('p.dim').text()).toBe('8 items match: Heat, Lost S1E2 …'));
  });
  it('a rule without a value yet is left out, not counted as matching nothing', async () => {
    const w = await open();
    await previewed();
    calls.length = 0;
    await addRule(w);
    expect(w.findAll('.rule')).toHaveLength(2);
    await new Promise(r => setTimeout(r, 300));
    expect(calls).toEqual([]);
    await rule(w, 1).get('input').setValue('Drama');
    expect((await previewed()).rules).toEqual([{ field: 'kind', op: 'is', value: 'movie' }, { field: 'genre', op: 'is', value: 'Drama' }]);
  });
});

describe('values', () => {
  it('numbers as numbers, days as numbers, a range as two', async () => {
    const w = await open();
    const r = () => rule(w, 0);
    await r().findAll('select')[0].setValue('year');
    expect(r().findAll('select')[1].findAll('option').map(o => o.text())).toEqual(['is', 'is_not', 'gt', 'lt', 'between', 'in']);
    await r().get('input').setValue('1995');
    expect((await previewed()).rules).toEqual([{ field: 'year', op: 'is', value: 1995 }]);
    await r().findAll('select')[1].setValue('between');
    await r().get('input').setValue('1990,1999');
    expect((await previewed()).rules).toEqual([{ field: 'year', op: 'between', value: [1990, 1999] }]);
    await r().findAll('select')[0].setValue('added_at');
    expect(r().findAll('select')[1].findAll('option').map(o => o.text())).toEqual(['gt', 'lt', 'in_last_days']);
    await r().findAll('select')[1].setValue('in_last_days');
    await r().get('input').setValue('30');
    expect((await previewed()).rules).toEqual([{ field: 'added_at', op: 'in_last_days', value: 30 }]);
  });
  it('a yes/no field: a choice of yes and no', async () => {
    const w = await open();
    await rule(w, 0).findAll('select')[0].setValue('unwatched');
    expect(rule(w, 0).find('input').exists()).toBe(false);
    expect((await previewed()).rules).toEqual([{ field: 'unwatched', op: 'is', value: true }]);
    await rule(w, 0).findAll('select')[2].setValue('false');
    expect((await previewed()).rules).toEqual([{ field: 'unwatched', op: 'is', value: false }]);
  });
  it('the sort fields are not offered as rules', async () => {
    const w = await open();
    expect(rule(w, 0).findAll('select')[0].findAll('option').map(o => o.text())).not.toContain('Title');
  });
});

describe('saving', () => {
  it('a new list: needs a name, then is made and opened, without a rule that has no value', async () => {
    const w = await open();
    await save(w);
    expect(w.get('.err').text()).toBe('Give it a name');
    await w.get('#sp-name').setValue('Neunziger');
    await addRule(w);
    await w.get('#sp-limit').setValue('20');
    await w.get('#sp-sort').setValue('random');
    await w.get('.checks input[type=checkbox]').setValue(true);
    await save(w);
    expect(calls.find(c => c.method === 'POST' && c.path === '/playlists')?.body).toEqual({
      title: 'Neunziger', kind: 'smart', shared: false, pinned: false,
      query: { match_all: true, rules: [{ field: 'kind', op: 'is', value: 'movie' }], sort: 'random', limit: 20, sections: [1] },
    });
    expect(w.emitted('close')).toHaveLength(1);
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/playlist/77'));
  });
  it("an old list: its rules changed, the rule being made kept in the editor", async () => {
    const pl = { id: 5, title: 'Drama', kind: 'smart', shared: true, query: { match_all: false, rules: [{ field: 'genre', op: 'is', value: 'Drama' }], sort: 'title', limit: null, sections: [2] } } as unknown as Playlist;
    const w = await open(pl);
    expect((w.get('#sp-match').element as HTMLSelectElement).value).toBe('any');
    await addRule(w);
    await save(w);
    expect(calls.find(c => c.method === 'PUT')?.body).toEqual({ title: 'Drama', shared: true, pinned: false, query: pl.query });
    expect(w.emitted('saved')).toHaveLength(1);
  });
  it('a default list keeps its English name unless renamed', async () => {
    setLang('de');
    const pl = { id: 5, title: 'Continue Watching', kind: 'smart', default: true, query: { match_all: true, rules: [], sort: 'title', limit: null, sections: [] } } as unknown as Playlist;
    const w = await open(pl);
    expect(w.find('input[type=checkbox][id]').exists()).toBe(false);
    await save(w);
    expect((calls.find(c => c.method === 'PUT')?.body as { title: string }).title).toBe('Continue Watching');
  });
  it("a refusal: the server's message, the editor stays", async () => {
    const w = await open();
    await w.get('#sp-name').setValue('X');
    calls = fakeServer({ 'POST /playlists': new Response('{"error":"Too many rules"}', { status: 400 }), 'POST /playlists/preview': hits(0) });
    await save(w);
    expect(w.get('.err').text()).toBe('Too many rules');
    expect(w.emitted('close')).toBeUndefined();
  });
});
