// Guest links: made by an admin in a title's "⋯" (GuestLinkDialog.vue), and what the guest opens (WatchView.vue):
// the title, then a player whose viewing is kept in the browser and goes on after a reload.
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import GuestLinkDialog from '../src/components/GuestLinkDialog.vue';
import RoomGuests from '../src/components/RoomGuests.vue';
import ItemMenu from '../src/components/ItemMenu.vue';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import WatchView from '../src/views/WatchView.vue';
import { fakeServer, type Call } from './server';

let calls: Call[];
const global = { plugins: [router], stubs: { teleport: true } };
const INFO = { title: 'Heat', year: 1995, summary: 'Cops and robbers', duration: 6000000, genres: ['Crime'], from: 'Anna', expiresAt: 2000000000, playsLeft: 1, poster: '/api/share/abc/poster', playing: false };
const STARTED = { ...INFO, playing: true, playsLeft: 0, key: 'k1', parts: [6000000], audio: [{ index: 1, language: 'ger', codec: 'aac', channels: 2 }, { index: 2, language: 'eng', codec: 'aac', channels: 2 }],
  subtitles: [{ n: '0', index: 0, language: 'ger', picture: false }, { n: '1', index: 1, language: 'eng', picture: true }] };

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined);
});
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); session.me = null; document.body.innerHTML = ''; });

describe('guest links', () => {
  it('an admin makes one, copies it and ends it', async () => {
    const share = { code: 'abc', link: 'http://nas/#/watch/abc', qr: '<svg></svg>', title: 'Heat', note: 'Oma', expiresAt: 2000000000, maxPlays: 2, plays: 0, active: true };
    let shares: unknown[] = [];
    calls = fakeServer({
      'GET /api/shares': () => ({ shares, publicUrl: false }),
      'POST /api/shares': () => { shares = [share]; return share; },
      'DELETE /api/shares/abc': () => { shares = []; return { ok: true }; },
    });
    const w = mount(GuestLinkDialog, { global, props: { item: { id: 10, type: 'movie', title: 'Heat' } as Item, name: 'Heat' } });
    await flushPromises();
    expect(w.text()).toContain('No public address is set');
    await w.get('#gl-days').setValue('7');
    await w.get('#gl-plays').setValue('2');
    await w.get('#gl-note').setValue('Oma');
    await w.findAll('button').find(b => b.text() === 'Create link')!.trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')!.body).toEqual({ item: 10, days: 7, plays: 2, note: 'Oma' });
    expect(w.get('.night-link').text()).toBe('http://nas/#/watch/abc');
    expect(w.get('.guest-links').text()).toContain('started 0 of 2 times');
    await w.findAll('.guest-links button').find(b => b.text() === 'End')!.trigger('click');
    await flushPromises();
    expect(w.find('.guest-links').exists()).toBe(false);
    w.unmount();
  });

  it('is in the menu for admins only, where switched on, on a movie or an episode', async () => {
    fakeServer({});
    const has = async (me: object, type: string) => {
      session.me = { id: 1, username: 'a', admin: true, prefs: {}, ...me } as never;
      const w = mount(ItemMenu, { global, props: { item: { id: 10, type, title: 'Heat' } as Item } });
      await w.get('button').trigger('click');
      const found = w.findAll('.menu-row').some(b => b.text() === 'Guest link…');
      w.unmount();
      return found;
    };
    expect(await has({ guest_links: true }, 'movie')).toBe(true);
    expect(await has({ guest_links: true }, 'show')).toBe(false);
    expect(await has({ guest_links: false }, 'movie')).toBe(false);
  });

  it('the guest sees the title, starts it, and picks sound and subtitles', async () => {
    calls = fakeServer({ 'GET /api/share/abc': INFO, 'POST /api/share/abc/start': STARTED,
      'GET /api/share/abc/k1/stream/decision': (c: Call) => (c.path.includes('audio=2') || c.path.includes('subtitle=1') ? { method: 'transcode', allowed: true, start: 0 } : { method: 'direct', allowed: true, start: 0 }) });
    const w = mount(WatchView, { global, props: { code: 'abc' } });
    await flushPromises();
    expect(w.text()).toContain('Anna invites you to watch:');
    expect(w.text()).toContain('It can be started once');
    await w.get('button.primary').trigger('click');
    await vi.waitFor(() => expect(w.find('video').attributes('src')).toContain('/api/share/abc/k1/stream/file?'));
    expect(JSON.parse(localStorage.getItem('watch:abc')!).key).toBe('k1');
    // Text subtitles come as a track, the picture ones are burned in.
    await w.get('[aria-label=Subtitles]').setValue('0');
    expect(w.find('track').attributes('src')).toBe('/api/share/abc/k1/stream/subtitles/0');
    await w.get('[aria-label=Subtitles]').setValue('1');
    await flushPromises();
    expect(w.find('video').attributes('src')).toMatch(/video\.mp4\?.*subtitle=1/);
    await w.get('[aria-label=Subtitles]').setValue('-1');
    await w.get('[aria-label=Audio]').setValue('2');
    await flushPromises();
    expect(w.find('video').attributes('src')).toMatch(/video\.mp4\?.*audio=2/);
    // A jump in a converted stream asks for it again from there.
    await w.get('.watch-seek').setValue(600);
    await w.get('.watch-seek').trigger('change');
    await flushPromises();
    expect(w.find('video').attributes('src')).toContain('offset=600.000');
    w.unmount();
  });

  it('a guest in a room joins with a name and follows it; steers only where the room lets guests', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {});
    let room = { position: 60000, paused: false, seq: 3, control: false, elsewhere: false, people: ['anna', 'Oma'] };
    const base = { ...STARTED, item: 32, title: 'Lost', key: 'k1', poster: '/api/guest-room/g/poster?item=32' };
    let next: Record<string, unknown> = {};
    calls = fakeServer({
      'GET /api/guest-room/g': (c: Call) => (c.path.includes('key=') ? { item: 32, room, ...next } : { ...INFO, item: 32, title: 'Lost', room: { ...room, people: ['anna'] } }),
      'POST /api/guest-room/g/join': () => ({ ...base, name: 'Oma', room }),
      'POST /api/guest-room/g/update': { seq: 9 },
      'GET /api/guest-room/g/k1/stream/decision': (c: Call) => ({ method: 'transcode', allowed: true, start: Number(/offset=([\d.]+)/.exec(c.path)![1]) }),
    });
    const w = mount(WatchView, { global, props: { code: 'g', room: true } });
    await flushPromises();
    expect(w.text()).toContain('Anna invites you to watch together:');
    await w.get('input').setValue('Oma');
    await w.get('form').trigger('submit');
    await vi.waitFor(() => expect(w.find('video').attributes('src')).toContain('/api/guest-room/g/k1/stream/video.mp4?offset=60.000'));
    expect(calls.find(c => c.method === 'POST')!.body).toEqual({ name: 'Oma' });
    expect(w.text()).toContain('Watching together: anna, Oma');
    // Only following: nothing to steer with.
    expect(w.find('[aria-label=Pause], [aria-label=Play]').exists()).toBe(false);
    expect(w.get('.watch-seek').attributes('disabled')).toBeDefined();
    // Someone jumps, then pauses.
    room = { ...room, position: 600000, seq: 4 };
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.find('video').attributes('src')).toContain('offset=600.000');
    room = { ...room, paused: true, seq: 5 };
    pause.mockClear();
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(pause).toHaveBeenCalled();
    // Guests may steer now: a jump goes to the others.
    room = { ...room, control: true };
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 60000);
    await w.get('.watch-seek').setValue(900);
    await w.get('.watch-seek').trigger('change');
    await flushPromises();
    expect(calls.filter(c => c.path.endsWith('/update')).at(-1)!.body).toMatchObject({ key: 'k1', position: 900000 });
    // On to the next episode; then to something the link is not for.
    next = { ...base, item: 33, episodeTitle: 'Two' };
    room = { ...room, position: 0, paused: false, seq: 10 };
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.text()).toContain('Two');
    next = { item: null };
    room = { ...room, elsewhere: true, seq: 11 };
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(w.text()).toContain('something this link is not for');
    w.unmount();
    vi.useRealTimers();
  });

  it('someone in a room makes the link for guests and lets them steer', async () => {
    const guest = { link: 'http://nas/#/join/g', qr: '<svg></svg>', control: false, guests: 0 };
    calls = fakeServer({ 'GET /api/together/r/guest': { guest: null, publicUrl: true }, 'POST /api/together/r/guest': (c: Call) => ({ guest: { ...guest, ...(c.body as object) }, publicUrl: true }), 'DELETE /api/together/r/guest': { ok: true } });
    const w = mount(RoomGuests, { global, props: { code: 'r' } });
    await flushPromises();
    await w.findAll('button').find(b => b.text() === 'Invite guests')!.trigger('click');
    await flushPromises();
    expect(w.get('.night-link').text()).toBe('http://nas/#/join/g');
    await w.get('input[type=checkbox]').setValue(true);
    await flushPromises();
    expect(calls.at(-1)!.body).toEqual({ control: true });
    await w.findAll('button').find(b => b.text() === 'End')!.trigger('click');
    await flushPromises();
    expect(w.text()).toContain('Invite guests');
    w.unmount();
  });

  it('goes on with the viewing kept in the browser; a kept one that is over is left', async () => {
    localStorage.setItem('watch:abc', JSON.stringify({ key: 'k1', at: 1200 }));
    calls = fakeServer({ 'GET /api/share/abc?key=k1': STARTED, 'POST /api/share/abc/start': STARTED, 'GET /api/share/abc/k1/stream/decision': { method: 'direct', allowed: true, start: 0 } });
    const w = mount(WatchView, { global, props: { code: 'abc' } });
    await flushPromises();
    await w.get('button.primary').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')!.body).toEqual({ key: 'k1' });
    w.unmount();
    localStorage.setItem('watch:abc', JSON.stringify({ key: 'old', at: 0 }));
    const gone = new Response(JSON.stringify({ error: 'This link is no longer valid' }), { status: 404, headers: { 'content-type': 'application/json' } });
    calls = fakeServer({ 'GET /api/share/abc': gone });
    const o = mount(WatchView, { global, props: { code: 'abc' } });
    await flushPromises();
    expect(calls.map(c => c.path)).toEqual(['/api/share/abc?key=old', '/api/share/abc']);
    expect(o.text()).toContain('This link is no longer valid');
    o.unmount();
  });
});
