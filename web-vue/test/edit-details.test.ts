// "Edit details" (components/EditDetails.vue): what is sent, numbers checked instead of taken away, the markers.
import { mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../src/i18n';
import EditDetails from '../src/components/EditDetails.vue';
import { fakeServer, settle, type Call } from './server';

const movie = (type = 'movie') => ({ MediaContainer: { Metadata: [{
  id: 42, type, title: 'Heat', titleSort: 'Heat', year: 1995, rating: 8.3, contentRating: 'FSK 16', studio: 'Warner', summary: 'Ein Überfall.', genres: ['Krimi', 'Drama'],
  extra: { directors: ['Michael Mann'], labels: ['Lieblinge'], original_title: 'Heat', originally_available: '1995-12-15T00:00:00Z' },
}] } });
const markers = { intro: [60000, 90000], credits: [6600000], source: 'chapters', introSource: 'manual', watchedAt: 6500000, duration: 6900000 };

let calls: Call[];
async function open(type = 'movie', mk: unknown = markers) {
  calls = fakeServer({
    'GET /library/metadata/42': movie(type),
    'GET /api/settings': { languages: [{ code: 'en-US', name: 'English' }] },
    'GET /library/metadata/42/markers': mk,
    'PUT /library/metadata/42': {},
    'PUT /library/metadata/42/markers': {},
  });
  const w = mount(EditDetails, { props: { id: 42 }, global: { stubs: { teleport: true } } });
  await settle();
  return w;
}
const tabTo = async (w: Awaited<ReturnType<typeof open>>, name: string) => {
  await w.findAll('.tabs button').find(b => b.text() === name)!.trigger('click');
};
const save = async (w: Awaited<ReturnType<typeof open>>) => {
  await w.get('.actions button.primary').trigger('click');
  await settle();
};
const sent = (path: string) => calls.find(c => c.method === 'PUT' && c.path === path)?.body as Record<string, unknown> | undefined;

beforeEach(() => setLang('en'));
afterEach(() => vi.unstubAllGlobals());

describe('saving', () => {
  it('sends every field: lists as text, numbers as numbers, an empty sort title left to the server', async () => {
    const w = await open();
    expect((w.get('#ed-year').element as HTMLInputElement).value).toBe('1995');
    await w.get('#ed-sort_title').setValue('  ');
    await w.get('#ed-year').setValue(' 1996 ');
    await w.get('#ed-rating').setValue('7,5');
    await save(w);
    const b = sent('/library/metadata/42')!;
    expect(b).toMatchObject({ title: 'Heat', year: 1996, rating: 7.5, genres: 'Krimi, Drama', directors: 'Michael Mann', labels: 'Lieblinge',
      originally_available: '1995-12-15', edition: '', language_override: '', credits_detection: '', use_original_title: '' });
    expect('sort_title' in b).toBe(false);
    expect(w.emitted('saved')).toHaveLength(1);
    expect(w.emitted('close')).toHaveLength(1);
  });
  it('an emptied year or rating is taken away', async () => {
    const w = await open();
    await w.get('#ed-year').setValue('');
    await w.get('#ed-rating').setValue('');
    await save(w);
    expect(sent('/library/metadata/42')).toMatchObject({ year: null, rating: null });
  });
  it('a year or rating that is not a number is refused, not taken away', async () => {
    const w = await open();
    await w.get('#ed-year').setValue('199o');
    await save(w);
    expect(w.get('.err').text()).toBe('Year: enter a number like 1999');
    await w.get('#ed-year').setValue('1999');
    await w.get('#ed-rating').setValue('acht');
    await tabTo(w, 'Tags');
    await save(w);
    expect(w.get('.err').text()).toBe('Rating: enter a number from 0 to 10');
    expect(w.find('#ed-rating').exists()).toBe(true);
    expect(calls.filter(c => c.method === 'PUT')).toEqual([]);
    expect(w.emitted('close')).toBeUndefined();
  });
  it('in German', async () => {
    setLang('de');
    const w = await open();
    await w.get('#ed-rating').setValue('acht');
    await save(w);
    expect(w.get('.err').text()).toBe('Bewertung: Gib eine Zahl von 0 bis 10 ein');
  });
  it('a show: no edition, no markers asked for or shown', async () => {
    const w = await open('show');
    expect(w.find('#ed-edition').exists()).toBe(false);
    expect(w.findAll('.tabs button').map(b => b.text())).not.toContain('Markers');
    expect(calls.some(c => c.path.endsWith('/markers'))).toBe(false);
    await save(w);
    expect('edition' in sent('/library/metadata/42')!).toBe(false);
  });
  it('the advanced choices', async () => {
    const w = await open();
    await tabTo(w, 'Advanced');
    await w.get('#ed-lang').setValue('en-US');
    await w.get('#ed-cd').setValue('off');
    await save(w);
    expect(sent('/library/metadata/42')).toMatchObject({ language_override: 'en-US', credits_detection: 'off' });
  });
  it("the server's refusal is shown and the dialog stays", async () => {
    const w = await open();
    calls = fakeServer({ 'PUT /library/metadata/42': new Response('{"error":"Read-only"}', { status: 403 }) });
    await save(w);
    expect(w.get('.err').text()).toBe('Read-only');
    expect(w.emitted('close')).toBeUndefined();
    expect(w.get('button.primary').attributes('disabled')).toBeUndefined();
  });
});

describe('markers', () => {
  it('where they come from and when it counts as watched', async () => {
    const w = await open();
    await tabTo(w, 'Markers');
    expect(w.get('p.dim').text()).toContain('Intro: set by hand.');
    expect(w.get('p.dim').text()).toContain('This video counts as watched at 1:48:20 of 1:55:00.');
    expect((w.get('#ed-is').element as HTMLInputElement).value).toBe('1:00');
    expect((w.get('#ed-cs').element as HTMLInputElement).value).toBe('1:50:00');
  });
  it('unchanged ones are not sent', async () => {
    const w = await open();
    await save(w);
    expect(sent('/library/metadata/42/markers')).toBeUndefined();
  });
  it('changed ones go as milliseconds; minutes:seconds and seconds alone are times too', async () => {
    const w = await open();
    await tabTo(w, 'Markers');
    await w.get('#ed-is').setValue('75');
    await w.get('#ed-ie').setValue('2:05');
    await w.get('#ed-cs').setValue('1:52:30');
    await save(w);
    expect(sent('/library/metadata/42/markers')).toEqual({ credits: [6750000], intro: [75000, 125000] });
  });
  it('a wrong time or an intro ending before it starts is refused', async () => {
    const w = await open();
    await tabTo(w, 'Markers');
    for (const bad of ['1:5x:00', '1::00', '-5', '1.5']) {
      await w.get('#ed-cs').setValue(bad);
      await save(w);
      expect(w.get('.err').text()).toBe('Enter a time like 1:52:30');
    }
    await w.get('#ed-cs').setValue('1:50:00');
    await w.get('#ed-ie').setValue('0:30');
    await save(w);
    expect(w.get('.err').text()).toBe('Enter the intro start and end, the end after the start');
    expect(calls.filter(c => c.method === 'PUT')).toEqual([]);
  });
  it('a wrong time on another tab: the markers are shown', async () => {
    const w = await open();
    await tabTo(w, 'Markers');
    await w.get('#ed-cs').setValue('x');
    await tabTo(w, 'General');
    await save(w);
    expect(w.find('#ed-cs').exists()).toBe(true);
  });
  it('emptied: a hand-set intro is taken back, credits found in the file stay', async () => {
    const w = await open();
    await tabTo(w, 'Markers');
    await w.get('#ed-is').setValue('');
    await w.get('#ed-ie').setValue('');
    await w.get('#ed-cs').setValue('');
    await save(w);
    expect(sent('/library/metadata/42/markers')).toEqual({ intro: null });
  });
});
