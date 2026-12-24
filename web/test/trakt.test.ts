// Settings → Trakt (components/settings/TraktPanel.vue): connecting with a code, syncing, the admins' part.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import TraktPanel from '../src/components/settings/TraktPanel.vue';
import { fakeServer, json, settle, type Answer, type Call } from './server';

const CONNECTED = { configured: true, connected: true, name: 'anna_t', last_sent: 'Heat (1995)', last_sync: 1764930000, sync_enabled: true,
  report: { at: 1764930000, pulled_watched: 3, pulled_ratings: 1, pulled_watchlist: 0, pushed_watched: 2, pushed_ratings: 0, pushed_watchlist: 4 },
  client_id: 'abc', client_secret_hint: '…f00', interval_minutes: 120, scrobble: true, send_marked_watched: false, sync_watched: true, sync_ratings: false, sync_watchlist: true };

let calls: Call[];
async function open(trakt: Answer, more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/trakt': trakt, 'PUT /api/trakt': {}, 'POST /api/trakt/sync': {}, 'POST /api/trakt/disconnect': {}, ...more });
  const w = mount(TraktPanel, { global: { stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body ?? null);
// (Read from the page itself: the wrapper's lookups can hand back a box that was replaced.)
const ticks = (w: VueWrapper) => [...(w.element as HTMLElement).querySelectorAll<HTMLInputElement>('.check-row input')].map(i => i.checked);

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
});
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('for everyone', () => {
  it('not set up: says an admin needs to', async () => {
    const w = await open({ configured: false, connected: false });
    expect(w.text()).toContain('An admin needs to create a Trakt app first.');
    expect(w.find('#tr-id').exists()).toBe(false);
  });
  it('connected: who as, what was sent and the last sync', async () => {
    const w = await open(CONNECTED);
    expect(w.get('h2').text()).toBe('Trakt connected');
    expect(w.text()).toContain('Connected as anna_t.');
    expect(w.text()).toContain('Last sent: Heat (1995)');
    expect(w.text()).toContain('from Trakt: 3 watched, 1 ratings, 0 on the watchlist; to Trakt: 2 watched, 0 ratings, 4 on the watchlist');
  });
  it('a sync that failed says why', async () => {
    const w = await open({ ...CONNECTED, report: { at: 1, error: 'Trakt is down' } });
    expect(w.get('p.dim .err').text()).toBe('· Trakt is down');
  });
  it('connecting: the code, asked about until it was typed in', async () => {
    vi.useFakeTimers();
    let n = 0;
    const w = await open(() => (n > 2 ? CONNECTED : { configured: true, connected: false }), {
      'POST /api/trakt/connect': { code: 'AB12CD', url: 'https://trakt.tv/activate', interval: 5 },
      'POST /api/trakt/poll': () => ({ status: ++n > 2 ? 'connected' : 'waiting' }),
    });
    await button(w, 'Connect Trakt').trigger('click');
    await vi.advanceTimersByTimeAsync(0);
    expect(w.get('.big-code').text()).toBe('AB12CD');
    expect(w.get('.modal a').attributes('href')).toBe('https://trakt.tv/activate');
    await vi.advanceTimersByTimeAsync(4900);
    expect(sent('POST', '/api/trakt/poll')).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(15000);
    expect(sent('POST', '/api/trakt/poll')).toHaveLength(3);
    expect(w.find('.modal').exists()).toBe(false);
    expect(w.text()).toContain('Connected to Trakt.');
    expect(w.text()).toContain('Connected as anna_t.');
  });
  it('connecting cancelled, told no, or the code ran out', async () => {
    vi.useFakeTimers();
    let answer = 'waiting';
    const w = await open({ configured: true, connected: false }, {
      'POST /api/trakt/connect': { code: 'AB12CD', url: 'https://trakt.tv/activate', interval: 1 },
      'POST /api/trakt/poll': () => ({ status: answer }),
    });
    await button(w, 'Connect Trakt').trigger('click');
    await vi.advanceTimersByTimeAsync(0);
    await button(w, 'Cancel').trigger('click');
    await vi.advanceTimersByTimeAsync(10000);
    expect(sent('POST', '/api/trakt/poll')).toHaveLength(0);
    answer = 'denied';
    await button(w, 'Connect Trakt').trigger('click');
    await vi.advanceTimersByTimeAsync(2000);
    expect(w.text()).toContain('Trakt was told no.');
    answer = 'expired';
    await button(w, 'Connect Trakt').trigger('click');
    await vi.advanceTimersByTimeAsync(2000);
    expect(w.text()).toContain('The code has expired. Try again.');
  });
  it('Sync now, then the page asked about while it syncs', async () => {
    vi.useFakeTimers();
    let n = 0;
    const w = await open(() => ({ ...CONNECTED, syncing: n++ === 1 }));
    await button(w, 'Sync now').trigger('click');
    await vi.advanceTimersByTimeAsync(0);
    expect(w.text()).toContain('Syncing with Trakt…');
    await vi.advanceTimersByTimeAsync(2000);
    expect(button(w, 'Syncing…').attributes('disabled')).toBeDefined();
    await vi.advanceTimersByTimeAsync(3000);
    expect(button(w, 'Sync now').attributes('disabled')).toBeUndefined();
    await vi.advanceTimersByTimeAsync(10000);
    expect(calls.filter(c => c.path === '/api/trakt')).toHaveLength(3);
    w.unmount();
  });
  it('disconnecting after asking', async () => {
    const w = await open(CONNECTED);
    await button(w, 'Disconnect').trigger('click');
    expect(sent('POST', '/api/trakt/disconnect')).toEqual([]);
    await w.get('.modal button.danger').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/trakt/disconnect')).toHaveLength(1);
  });
});

describe('for admins', () => {
  beforeEach(() => { session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never; });
  it('the app: its ID, the secret kept unless a new one is typed', async () => {
    const w = await open(CONNECTED);
    expect((w.get('#tr-id').element as HTMLInputElement).value).toBe('abc');
    expect(w.get('#tr-secret').attributes('placeholder')).toBe('kept (…f00)');
    await w.get('#tr-id').setValue('neu');
    await w.findAll('.actions button').find(b => b.text() === 'Save')!.trigger('click');
    await flushPromises();
    expect(sent('PUT', '/api/trakt')).toEqual([{ client_id: 'neu', client_secret: '' }]);
    expect(w.text()).toContain('Saved');
  });
  it('the ticks and the interval are sent', async () => {
    const w = await open(CONNECTED);
    expect(ticks(w)).toEqual([true, false, true, true, false, true]);
    await w.findAll('.check-row input')[4].setValue(true);
    await flushPromises();
    await w.get('#tr-every').setValue('30');
    await w.findAll('.actions button').filter(b => b.text() === 'Save').at(-1)!.trigger('click');
    await flushPromises();
    expect(sent('PUT', '/api/trakt')).toEqual([{ sync_ratings: true }, { interval_minutes: 30 }]);
  });
  it('a tick the server refused: its message, and the tick as it is there', async () => {
    const w = await open(CONNECTED, { 'PUT /api/trakt': json({ error: 'Not allowed' }, 403) });
    await w.findAll('.check-row input')[0].setValue(false);
    await settle();
    expect(w.get('.err').text()).toBe('Not allowed');
    expect(ticks(w)[0]).toBe(true);
  });
});
