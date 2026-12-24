// Own channels (views/ChannelsView.vue): what is on now and next, switching on joins it at its place, the
// programme, and making, changing and removing a channel (admins).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import ChannelsView from '../src/views/ChannelsView.vue';
import { fakeServer, type Answer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const NOW = Date.now();
const ep = (id: number, index: number, title: string) => ({ id, ratingKey: String(id), type: 'episode', title, grandparentTitle: 'Lost', parentIndex: 1, index, thumb: `/t/${id}` });
const slot = (start: number, minutes: number, item: unknown) => ({ start, end: start + minutes * 60_000, offset: Math.max(0, NOW - start), item });
const LOST = { id: 1, name: 'Lost-TV', source: 'show', value: '30', section: null, shuffle: false, label: 'Lost',
  now: slot(NOW - 10 * 60_000, 40, ep(32, 1, 'Pilot')), next: slot(NOW + 30 * 60_000, 45, ep(33, 2, 'Tabula Rasa')) };
const EMPTY = { id: 2, name: 'Western', source: 'genre', value: 'Western', section: 1, shuffle: true, label: 'Western', now: null, next: null };

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, channels: true, prefs: {} } as never;
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => { vi.unstubAllGlobals(); document.body.innerHTML = ''; });

async function open(routes: Record<string, Answer> = {}, admin = true) {
  calls = fakeServer({
    'GET /api/channels': { channels: admin ? [LOST, EMPTY] : [LOST], now: NOW, can_edit: admin },
    'GET /api/channels/1': { channel: { ...LOST, guide: [LOST.now, LOST.next] }, now: NOW },
    'GET /api/channels/sources': { shows: [{ id: 30, title: 'Lost', year: 2004, section: 2 }], collections: ['James Bond'], genres: ['Krimi', 'Western'] },
    'POST /api/channels': { id: 3 }, 'PATCH /api/channels/1': {}, 'DELETE /api/channels/2': { ok: true },
    ...routes,
  });
  await router.replace('/channels');
  const w = mount(ChannelsView, { global });
  await flushPromises();
  return w;
}
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body);

describe('the channels', () => {
  it('what is on now, how far, and what comes next', async () => {
    const w = await open();
    const card = w.findAll('.ch')[0];
    expect(card.get('.ch-name').text()).toBe('Lost-TV');
    expect(card.get('.ch-now').text()).toBe('Lost');
    expect(card.text()).toContain('S1E1 · Pilot');
    expect(Number.parseFloat(card.get('.ch-bar span').attributes('style')!.replace(/[^0-9.]/g, ''))).toBeCloseTo(25, 0);
    expect(card.get('.ch-next').text()).toMatch(/^Then .+: Lost · S1E2 · Tabula Rasa$/);
    expect(w.findAll('.ch')[1].text()).toContain('Nothing is on here for you');
  });
  it('switching on plays what is on now from its place, as a channel', async () => {
    const w = await open();
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    await w.get('.ch-main').trigger('click');
    await flushPromises();
    const offset = Math.floor((NOW - LOST.now.start) / 1000);
    expect(push).toHaveBeenCalledWith({ name: 'play', params: { id: '32' }, query: { channel: '1', t: String(offset) } });
    push.mockRestore();
  });
  it('the programme of the next hours', async () => {
    const w = await open();
    await w.findAll('.ch')[0].findAll('button').find(b => b.text() === 'Programme')!.trigger('click');
    await flushPromises();
    const rows = w.findAll('.ch-guide li');
    expect(rows.map(l => l.findAll('.ch-what b, .ch-what small').slice(0, 2).map(x => x.text()))).toEqual([['Lost', 'S1E1 · Pilot'], ['Lost', 'S1E2 · Tabula Rasa']]);
    expect(rows.map(l => l.find('.ch-live').exists())).toEqual([true, false]);
    expect(rows[1].get('img').attributes('src')).toContain('/t/33');
  });
  it('the TV guide: all channels under one another; what is on switches on, a later title opens its page', async () => {
    const w = await open({ 'GET /api/channels': { channels: [{ ...LOST, guide: [LOST.now, LOST.next] }, EMPTY], now: NOW, can_edit: true } });
    await button(w, 'TV guide').trigger('click');
    await flushPromises();
    expect(calls.map(c => c.path)).toContain('/api/channels?hours=12');
    expect(w.findAll('button.epg-name').map(b => b.text())).toEqual(['Lost-TV', 'Western']);
    const slots = w.findAll('.epg-slot');
    expect(slots.map(s => s.classes('on'))).toEqual([true, false]);
    expect(slots[1].attributes('style')).toContain('width: 222px'); // 45 minutes, 5 px each, and a gap
    expect(slots[1].attributes('title')).toContain('Lost · S1E2 · Tabula Rasa');
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    await slots[1].trigger('click');
    expect(push).toHaveBeenCalledWith({ name: 'item', params: { id: '33' } });
    await slots[0].trigger('click');
    await flushPromises();
    expect(push).toHaveBeenLastCalledWith(expect.objectContaining({ name: 'play', params: { id: '32' } }));
    push.mockRestore();
    // Kept in this browser.
    expect((await open()).find('.epg').exists()).toBe(true);
    localStorage.removeItem('channelView');
  });
  it('in the break after a movie: when it goes on; switching on hands the player the moment', async () => {
    const next = slot(NOW + 5 * 60_000, 100, { id: 7, ratingKey: '7', type: 'movie', title: 'Heat', year: 1995 });
    const film = { ...EMPTY, id: 3, name: 'Kino', pause: 10, now: next, next: null };
    const w = await open({ 'GET /api/channels': { channels: [film], now: NOW, can_edit: false }, 'GET /api/channels/3': { channel: { ...film, guide: [next] }, now: NOW } });
    expect(w.get('.ch').text()).toContain('Break · on again at');
    expect(w.find('.ch-bar').exists()).toBe(false);
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    await w.get('.ch-main').trigger('click');
    await flushPromises();
    const q = (push.mock.lastCall![0] as unknown as { query: Record<string, string> }).query;
    expect([q.t, q.channel]).toEqual(['0', '3']);
    expect(Math.abs(Number(q.air) - (NOW + 5 * 60_000))).toBeLessThan(5000);
    push.mockRestore();
    await button(w, 'Programme').trigger('click');
    await flushPromises();
    expect(w.findAll('.ch-guide li').map(l => l.classes().join())).toEqual(['ch-pause', '']);
  });
  it('someone who is no admin cannot change them', async () => {
    const w = await open({}, false);
    expect(w.text()).not.toContain('New channel');
    expect(w.findAll('button').map(b => b.text())).not.toContain('Change');
  });
});

describe('making one', () => {
  it('from a genre in one library, shuffled, named after it', async () => {
    const w = await open();
    await button(w, 'New channel').trigger('click');
    await flushPromises();
    const selects = () => w.findAll('.form-grid select');
    await selects()[0].setValue('genre');
    await flushPromises();
    await selects()[1].setValue('1');
    await flushPromises();
    expect(calls.map(c => c.path)).toContain('/api/channels/sources?section=1');
    await selects()[2].setValue('Krimi');
    expect((w.get('.form-grid input').element as HTMLInputElement).value).toBe('Krimi');
    await w.get('.modal input[type=checkbox]').setValue(true);
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/channels')).toEqual([{ name: 'Krimi', source: 'genre', value: 'Krimi', section: 1, shuffle: true, pause: 0 }]);
  });
  it('nothing chosen: said; the server refusing: its message', async () => {
    const w = await open({ 'POST /api/channels': () => new Response(JSON.stringify({ error: 'There is nothing to show for this' }), { status: 400 }) });
    await button(w, 'New channel').trigger('click');
    await flushPromises();
    await button(w, 'Save').trigger('click');
    expect(w.text()).toContain('Choose what it shows');
    await w.findAll('.form-grid select')[1].setValue('30');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/channels')).toEqual([{ name: 'Lost', source: 'show', value: '30', section: null, shuffle: false, pause: 0 }]);
    expect(w.text()).toContain('There is nothing to show for this');
  });
  it('changed and removed', async () => {
    const w = await open();
    await w.findAll('.ch')[0].findAll('button').find(b => b.text() === 'Change')!.trigger('click');
    await flushPromises();
    await w.get('.form-grid input').setValue('Lost am Abend');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(sent('PATCH', '/api/channels/1')).toEqual([{ name: 'Lost am Abend', source: 'show', value: '30', section: null, shuffle: false, pause: 0 }]);
    await w.findAll('.ch')[1].findAll('button').find(b => b.text() === 'Remove')!.trigger('click');
    await button(w, 'Remove').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/channels/2')).toBe(true);
  });
});

describe('suggestions', () => {
  it('all ticked; one taken off; the rest made with one click', async () => {
    const w = await open({ 'GET /api/channels/suggestions': { suggestions: [
      { name: 'Komödie', source: 'genre', value: 'Komödie', shuffle: true, count: 40 },
      { name: 'James Bond', source: 'collection', value: 'James Bond', shuffle: false, count: 25 },
      { name: 'Lost', source: 'show', value: '30', shuffle: true, count: 120 },
    ] } });
    await button(w, 'Suggestions').trigger('click');
    await flushPromises();
    const boxes = w.findAll('.checks input');
    expect(boxes.map(b => (b.element as HTMLInputElement).checked)).toEqual([true, true, true]);
    expect(w.get('.checks').text()).toContain('Show · 120 episodes · shuffled');
    await boxes[1].setValue(false);
    await button(w, 'Make 2').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/channels')).toEqual([
      { name: 'Komödie', source: 'genre', value: 'Komödie', section: null, shuffle: true },
      { name: 'Lost', source: 'show', value: '30', section: null, shuffle: true },
    ]);
  });
});
