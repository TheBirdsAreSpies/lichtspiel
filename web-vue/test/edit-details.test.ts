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

describe('the pictures', () => {
  const slot = (w: Awaited<ReturnType<typeof open>>, name: string) => w.findAll('.pic').find(p => p.get('b').text() === name)!;
  const click = async (el: ReturnType<Awaited<ReturnType<typeof open>>['get']>, text: string) => {
    await el.findAll('button').find(b => b.text() === text)!.trigger('click');
    await settle();
  };
  it('each slot; one chosen from TMDB, one from an address, one removed', async () => {
    const w = await open();
    calls = fakeServer({
      'GET /library/metadata/42/images/poster': { images: [{ preview: '/p/small.jpg', url: 'https://tmdb/p.jpg', lang: 'de', width: 1000, height: 1500 }, { preview: '/p/2.jpg', url: 'https://tmdb/q.jpg' }] },
      'GET /library/metadata/42/images/logo': { images: [] },
      'PUT /library/metadata/42/image/poster': {}, 'PUT /library/metadata/42/image/art': {}, 'DELETE /library/metadata/42/image/square': {},
    });
    await tabTo(w, 'Pictures');
    expect(w.findAll('.pic b').map(b => b.text())).toEqual(['Poster', 'Background', 'Logo', 'Square poster']);
    expect(slot(w, 'Square poster').findAll('button').map(b => b.text())).not.toContain('Choose from TMDB');
    await click(slot(w, 'Poster'), 'Choose from TMDB');
    const picks = slot(w, 'Poster').findAll('.tmdb-pic');
    expect(picks.map(p => p.attributes('title'))).toEqual(['DE · 1000×1500', 'no text']);
    await picks[0].trigger('click');
    await settle();
    expect(w.text()).toContain('Picture saved');
    expect(slot(w, 'Poster').find('.tmdb-pics').exists()).toBe(false);
    await click(slot(w, 'Logo'), 'Choose from TMDB');
    expect(slot(w, 'Logo').text()).toContain('TMDB has no pictures of this kind for it.');
    const addr = slot(w, 'Background').get('.addr input');
    await addr.setValue('  https://example.org/bg.jpg ');
    await click(slot(w, 'Background'), 'Use this address');
    await click(slot(w, 'Square poster'), 'Remove');
    expect(w.text()).toContain('Picture removed');
    expect(slot(w, 'Square poster').text()).toContain('No picture');
    expect(calls.filter(c => c.method !== 'GET').map(c => [c.method, c.path, c.body ?? null])).toEqual([
      ['PUT', '/library/metadata/42/image/poster', { url: 'https://tmdb/p.jpg' }],
      ['PUT', '/library/metadata/42/image/art', { url: 'https://example.org/bg.jpg' }],
      ['DELETE', '/library/metadata/42/image/square', null]]);
  });
  it('a refusal and a picture too big are said; one that does not load shows none', async () => {
    const w = await open();
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"No TMDB key"}', { status: 400 })));
    await tabTo(w, 'Pictures');
    await click(slot(w, 'Poster'), 'Choose from TMDB');
    expect(slot(w, 'Poster').text()).toContain('No TMDB key');
    await click(slot(w, 'Poster'), 'Remove');
    expect(w.text()).toContain('No TMDB key');
    const input = slot(w, 'Logo').get<HTMLInputElement>('input[type=file]');
    const big = new File(['x'], 'big.png', { type: 'image/png' });
    Object.defineProperty(big, 'size', { value: 4 * 1024 * 1024 });
    Object.defineProperty(input.element, 'files', { value: [big], configurable: true });
    await input.trigger('change');
    expect(w.text()).toContain('The picture is too big (3 MB at most)');
    await slot(w, 'Background').get('img').trigger('error');
    expect(slot(w, 'Background').text()).toContain('No picture');
  });
  it('an upload is sent as data', async () => {
    const w = await open();
    calls = fakeServer({ 'PUT /library/metadata/42/image/art': {} });
    await tabTo(w, 'Pictures');
    const input = slot(w, 'Background').get<HTMLInputElement>('input[type=file]');
    Object.defineProperty(input.element, 'files', { value: [new File(['img'], 'a.png', { type: 'image/png' })], configurable: true });
    await input.trigger('change');
    await vi.waitFor(() => expect(calls).toHaveLength(1));
    expect((calls[0].body as { data: string }).data).toMatch(/^data:image\/png;base64,/);
  });
});

describe('the rest', () => {
  it('Info: id, kind, when added and updated, the path', async () => {
    calls = fakeServer({ 'GET /library/metadata/42': { MediaContainer: { Metadata: [{ id: 42, type: 'movie', title: 'Heat', addedAt: 1_700_000_000, updatedAt: 1_700_000_500,
      Media: [{ file: '/movies/Heat.mkv' }] }] } } });
    const w = mount(EditDetails, { props: { id: 42 }, global: { stubs: { teleport: true } } });
    await settle();
    expect(w.findAll('.tabs button').map(b => b.text())).not.toContain('Markers');
    await tabTo(w as never, 'Info');
    expect(w.get('.kv').text()).toContain('42');
    expect(w.get('.kv').text()).toContain('/movies/Heat.mkv');
    expect(w.findAll('.kv .dim').map(d => d.text())).toEqual(['ID', 'Type', 'Added', 'Last updated', 'Path']);
  });
  it('not found, or not readable', async () => {
    fakeServer({ 'GET /library/metadata/42': { MediaContainer: { Metadata: [] } } });
    let w = mount(EditDetails, { props: { id: 42 }, global: { stubs: { teleport: true } } });
    await settle();
    expect(w.get('.err').text()).toBe('Not found');
    expect(w.get('button.primary').attributes('disabled')).toBeDefined();
    fakeServer({ 'GET /library/metadata/42': new Response('{"error":"Not yours"}', { status: 403 }) });
    w = mount(EditDetails, { props: { id: 42 }, global: { stubs: { teleport: true } } });
    await settle();
    expect(w.get('.err').text()).toBe('Not yours');
  });
  it('detection said with its failures; credits detected again; hand-set credits emptied are taken back', async () => {
    const w = await open('movie', { ...markers, source: 'manual', introSource: 'sound', errors: 2 });
    await tabTo(w, 'Markers');
    expect(w.get('p.dim').text()).toContain('Intro: found by comparing the sound of the episodes.');
    expect(w.get('p.dim').text()).toContain('Credits: set by hand; detection failed 2 time(s).');
    fakeServer({ 'POST /library/metadata/42/credits': {}, 'PUT /library/metadata/42': {}, 'PUT /library/metadata/42/markers': {} });
    await w.findAll('button').find(b => b.text() === 'Detect credits again')!.trigger('click');
    await settle();
    expect(w.text()).toContain('Detecting credits…');
    calls = fakeServer({ 'PUT /library/metadata/42': {}, 'PUT /library/metadata/42/markers': {} });
    await w.get('#ed-cs').setValue('');
    await w.get('#ed-is').setValue('');
    await w.get('#ed-ie').setValue('');
    await save(w);
    expect(sent('/library/metadata/42/markers')).toEqual({ credits: null });
  });
});
