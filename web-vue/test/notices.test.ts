// The bell (components/NoticeBell.vue): how many are new, the list with what each one says, a click to the
// title (marked read), all read and clearing; nothing with notifications switched off.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import NoticeBell from '../src/components/NoticeBell.vue';
import { fakeServer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true } };
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const NOW = Date.now() / 1000;
const LIST = [
  { id: 4, kind: 'episode', at: NOW - 120, read: false, count: 1, detail: 'S1E4 · Walkabout', text: '', latest: '34', item: { ratingKey: '30', type: 'show', title: 'Lost', thumb: '/t/30' } },
  { id: 3, kind: 'episode', at: NOW - 3600 * 3, read: false, count: 3, detail: '', text: '', latest: '50', item: { ratingKey: '40', type: 'show', title: 'Dark' } },
  { id: 2, kind: 'download', at: NOW - 86400 * 3, read: true, count: 1, detail: '', text: '', latest: null, item: { ratingKey: '10', type: 'movie', title: 'Heat' } },
  { id: 1, kind: 'plugin', at: NOW - 86400 * 4, read: true, count: 1, detail: '', text: 'Backup done', latest: null, item: null },
];

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'anna', admin: false, notifications: true, prefs: {} } as never;
});
afterEach(() => { vi.unstubAllGlobals(); document.body.innerHTML = ''; });

async function open(on = true) {
  // As the server: what was marked read stays read.
  const list = LIST.map(n => ({ ...n }));
  calls = fakeServer({
    'GET /api/notifications': () => ({ unread: list.filter(n => !n.read).length, notifications: list.map(n => ({ ...n })) }),
    'POST /api/notifications/read': (c: Call) => { const id = (c.body as { id?: number }).id; list.forEach(n => { if (id === undefined || n.id === id) n.read = true; }); return { ok: true }; },
    'DELETE /api/notifications': () => { list.length = 0; return { ok: true }; },
  });
  (session.me as { notifications: boolean }).notifications = on;
  const w = mount(NoticeBell, { global });
  await flushPromises();
  return w;
}

describe('the bell', () => {
  it('shows how many are new, and lists what each says', async () => {
    const w = await open();
    expect(w.get('.bellbtn b').text()).toBe('2');
    await w.get('.bellbtn').trigger('click');
    await flushPromises();
    const rows = w.findAll('.bell-list .li');
    expect(rows.map(r => r.get('b').text())).toEqual(['New episode of Lost', '3 new episodes of Dark', 'Your download is ready', 'Backup done']);
    expect(rows[0].text()).toContain('S1E4 · Walkabout');
    expect(rows[0].text()).toContain('2 min ago');
    expect(rows[2].text()).toContain('Heat');
    expect(rows.map(r => r.classes('unread'))).toEqual([true, true, false, false]);
  });
  it('a click goes to the episode (or the show, or the downloads) and marks it read', async () => {
    const w = await open();
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    await w.get('.bellbtn').trigger('click');
    await w.findAll('.bell-list .li')[0].trigger('click');
    await flushPromises();
    expect(push).toHaveBeenLastCalledWith('/item/34');
    expect(calls.filter(c => c.method === 'POST').map(c => c.body)).toEqual([{ id: 4 }]);
    expect(w.get('.bellbtn b').text()).toBe('1');
    await w.get('.bellbtn').trigger('click');
    await flushPromises();
    await w.findAll('.bell-list .li')[1].trigger('click');
    expect(push).toHaveBeenLastCalledWith('/item/40');
    await w.get('.bellbtn').trigger('click');
    await flushPromises();
    await w.findAll('.bell-list .li')[2].trigger('click');
    expect(push).toHaveBeenLastCalledWith('/downloads');
  });
  it('all read, and cleared', async () => {
    const w = await open();
    await w.get('.bellbtn').trigger('click');
    await button(w, 'Mark all as read').trigger('click');
    await flushPromises();
    expect(w.find('.bellbtn b').exists()).toBe(false);
    expect(calls.filter(c => c.method === 'POST').map(c => c.body)).toEqual([{}]);
    await button(w, 'Clear all').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/notifications')).toBe(true);
    expect(w.find('.bell-list').exists()).toBe(false);
  });
  it('switched off: no bell, nothing asked', async () => {
    const w = await open(false);
    expect(w.find('.bellbtn').exists()).toBe(false);
    expect(calls).toEqual([]);
  });
});
