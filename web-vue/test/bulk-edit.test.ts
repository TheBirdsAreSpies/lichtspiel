// Several titles' details in one box (components/BulkEdit.vue) and your own stars (components/StarRating.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import BulkEdit from '../src/components/BulkEdit.vue';
import StarRating from '../src/components/StarRating.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const md = (it: Record<string, unknown>) => ({ MediaContainer: { Metadata: [it] } });
const HEAT = { id: 11, type: 'movie', title: 'Heat', year: 1995, studio: 'Warner', genres: ['Krimi', 'Drama'], extra: { directors: ['Michael Mann'], labels: ['4K'] } };
const RONIN = { id: 12, type: 'movie', title: 'Ronin', year: 1998, studio: 'Warner', genres: ['Krimi', 'Action'], extra: { directors: ['John Frankenheimer'] } };
async function open(items: Record<string, unknown>[], more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/settings': { languages: [{ code: 'de', name: 'Deutsch' }] }, ...Object.fromEntries(items.map(it => [`GET /library/metadata/${it.id}`, md(it)])), ...more });
  w = mount(BulkEdit, { props: { ids: items.map(it => it.id as number) }, global: { stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
const input = (w: VueWrapper, key: string) => w.get('#b-' + key).element as HTMLInputElement;
const tab = async (w: VueWrapper, name: string) => { await w.findAll('.tabs button').find(b => b.text() === name)!.trigger('click'); };
const save = async (w: VueWrapper) => { await w.findAll('button').find(b => b.text() === 'Save')!.trigger('click'); await flushPromises(); };
const puts = () => calls.filter(c => c.method === 'PUT').map(c => [c.path, c.body]);

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('editing several titles', () => {
  it('the same value shown, a different one as "Mixed"; tags in common', async () => {
    const w = await open([HEAT, RONIN]);
    expect(input(w, 'studio').value).toBe('Warner');
    expect(input(w, 'year').value).toBe('');
    expect(input(w, 'year').placeholder).toBe('Mixed');
    await tab(w, 'Tags');
    expect(input(w, 'genres').value).toBe('Krimi');
    expect(w.text()).toContain('What only some of the titles have stays as it is.');
  });

  it('only what changed is sent; a tag added to and taken from each, the rest of each kept', async () => {
    const w = await open([HEAT, RONIN], { 'PUT /library/metadata/11': {}, 'PUT /library/metadata/12': {} });
    await w.get('#b-year').setValue('2000');
    await tab(w, 'Tags');
    await w.get('#b-genres').setValue('Thriller');
    await save(w);
    expect(puts()).toEqual([
      ['/library/metadata/11', { year: 2000, genres: ['Drama', 'Thriller'] }],
      ['/library/metadata/12', { year: 2000, genres: ['Action', 'Thriller'] }],
    ]);
    expect(toastState.text).toBe('2 titles saved');
    expect(w.emitted('saved')).toHaveLength(1);
  });

  it('nothing changed: nothing sent', async () => {
    const w = await open([HEAT, RONIN]);
    await save(w);
    expect(puts()).toEqual([]);
    expect(toastState.text).toBe('Nothing changed');
    expect(w.emitted('close')).toHaveLength(1);
  });

  it('a decimal comma; an emptied number is taken away', async () => {
    const w = await open([HEAT, { ...RONIN, year: 1995 }], { 'PUT /library/metadata/11': {}, 'PUT /library/metadata/12': {} });
    await w.get('#b-rating').setValue('7,5');
    await w.get('#b-year').setValue('');
    await save(w);
    expect(puts().map(p => p[1])).toEqual([{ year: null, rating: 7.5 }, { year: null, rating: 7.5 }]);
  });

  it('"Edition" only for movies and episodes, also after shows were edited', async () => {
    let w = await open([{ id: 30, type: 'show', title: 'Lost' }, { id: 31, type: 'show', title: 'Lost Girl' }]);
    expect(w.find('#b-edition').exists()).toBe(false);
    w.unmount();
    w = await open([HEAT, RONIN]);
    expect(w.find('#b-edition').exists()).toBe(true);
  });

  it('a refusal is said and the box stays', async () => {
    const w = await open([HEAT, RONIN], { 'PUT /library/metadata/11': json({ error: 'Read-only library' }, 403) });
    await w.get('#b-studio').setValue('Fox');
    await save(w);
    expect(toastState.text).toBe('Read-only library');
    expect(w.emitted('close')).toBeUndefined();
    expect(w.findAll('button').find(b => b.text() === 'Save')!.attributes('disabled')).toBeUndefined();
  });
});

describe('your stars', () => {
  it('a click on the right half the whole star, on the left half the half; cleared', async () => {
    calls = fakeServer({ 'POST /:/rate': {} });
    w = mount(StarRating, { props: { id: 7, rating: 6 } });
    expect(w.findAll('button.on')).toHaveLength(3);
    const star = w.findAll('button')[3];
    vi.spyOn(star.element, 'getBoundingClientRect').mockReturnValue({ left: 100, width: 20 } as DOMRect);
    await star.trigger('click', { clientX: 103, detail: 1 });
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/:/rate?key=7&rating=7');
    expect(toastState.text).toBe('Rated 3.5 of 5 stars');
    expect(w.findAll('button.half')).toHaveLength(1);
    await star.trigger('click', { clientX: 115, detail: 1 });
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/:/rate?key=7&rating=8');
    // With the keyboard (no place): the whole star.
    await w.findAll('button')[0].trigger('click', { detail: 0 });
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/:/rate?key=7&rating=2');
    await w.get('button.clear').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/:/rate?key=7&rating=-1');
    expect(toastState.text).toBe('Rating removed');
    expect(w.findAll('button.on')).toHaveLength(0);
  });
});
