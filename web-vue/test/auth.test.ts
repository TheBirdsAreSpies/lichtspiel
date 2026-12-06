// The other ways in (views/AuthView.vue): with the phone (a code), a forgotten password, its new one, an invite.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import AuthView from '../src/views/AuthView.vue';
import { fakeServer, json, signedIn, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
async function open(path: string, routes: Record<string, Answer>) {
  calls = fakeServer({ ...signedIn(), ...routes });
  await router.push(path);
  w = mount(AuthView, { global: { plugins: [router] } });
  await flushPromises();
  return w;
}
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body);

beforeEach(() => { setLang('en'); session.me = null; localStorage.clear(); });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); session.me = null; });

describe('with the phone', () => {
  it('shows a code and the QR code, asks until the phone confirmed, then signs in', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let status: Record<string, unknown> = { status: 'waiting' };
    const w = await open('/login/code', { 'POST /api/link': { id: 'r1', code: 'K7Q2', qr: '<svg class="q"></svg>' }, 'GET /api/link/r1': () => status });
    expect(w.get('.big-code').text()).toBe('K7Q2');
    expect(w.find('.qr svg.q').exists()).toBe(true);
    expect(sent('POST', '/api/link')[0]).toMatchObject({ link: expect.stringContaining('http') });
    await vi.advanceTimersByTimeAsync(3000);
    expect(sent('GET', '/api/link/r1')).toHaveLength(1);
    status = { status: 'ok', token: 'tok-1' };
    await vi.advanceTimersByTimeAsync(3000);
    await flushPromises();
    expect(session.me?.username).toBe('anna');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/'));
  });

  it('an expired code is replaced by a new one', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let n = 0;
    const w = await open('/login/code', {
      'POST /api/link': () => ({ id: 'r' + ++n, code: 'C' + n }),
      'GET /api/link/r1': json({ error: 'expired' }, 410),
      'GET /api/link/r2': { status: 'waiting' },
    });
    expect(w.get('.big-code').text()).toBe('C1');
    await vi.advanceTimersByTimeAsync(3000);
    await flushPromises();
    expect(w.get('.big-code').text()).toBe('C2');
  });

  it('a server that cannot make a code says why and tries again; leaving the page stops the asking', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let fail = true;
    const w = await open('/login/code', { 'POST /api/link': () => (fail ? json({ error: 'Too many codes' }, 429) : { id: 'r9', code: 'OK' }), 'GET /api/link/r9': { status: 'waiting' } });
    expect(w.get('.err').text()).toBe('Too many codes');
    fail = false;
    await vi.advanceTimersByTimeAsync(3000);
    expect(w.get('.big-code').text()).toBe('OK');
    expect(w.find('.err').exists()).toBe(false);
    w.unmount();
    const before = calls.length;
    await vi.advanceTimersByTimeAsync(9000);
    expect(calls).toHaveLength(before);
  });
});

describe('a forgotten password', () => {
  it('sends the link and says where to look', async () => {
    const w = await open('/forgot', { 'POST /api/password/forgot': {} });
    await w.get('#a-name').setValue('anna');
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(sent('POST', '/api/password/forgot')).toEqual([{ name: 'anna', lang: 'en' }]);
    expect(w.get('h1').text()).toBe('Look in your mailbox');
  });

  it('a server without mail says so', async () => {
    const w = await open('/forgot', { 'POST /api/password/forgot': json({ error: 'This server cannot send e-mail.' }, 503) });
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(w.get('.err').text()).toBe('This server cannot send e-mail.');
    expect(w.get('button').attributes('disabled')).toBeUndefined();
  });
});

describe('a new password', () => {
  it('for whom, twice the same, then saved', async () => {
    const w = await open('/reset/c0de', { 'GET /api/password/reset/c0de': { username: 'anna', server: 'Kino' }, 'POST /api/password/reset/c0de': {} });
    expect(w.text()).toContain('For anna on Kino.');
    await w.get('#a-pw').setValue('geheim1');
    await w.get('#a-pw2').setValue('geheim2');
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(w.get('.err').text()).toBe('The two passwords are not the same');
    expect(sent('POST', '/api/password/reset/c0de')).toHaveLength(0);
    await w.get('#a-pw2').setValue('geheim1');
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(sent('POST', '/api/password/reset/c0de')).toEqual([{ password: 'geheim1' }]);
    expect(w.text()).toContain('Password saved. Sign in with the new one.');
  });

  it('a link no longer valid: why, and the way to a new one', async () => {
    const w = await open('/reset/old', { 'GET /api/password/reset/old': json({ error: 'This link is no longer valid.' }, 410) });
    expect(w.get('.err').text()).toBe('This link is no longer valid.');
    expect(w.get('a').attributes('href')).toContain('/forgot');
  });
});

describe('an invite', () => {
  it('who invited, the e-mail filled in, joined and signed in', async () => {
    const w = await open('/invite/inv1', {
      'GET /api/invites/inv1': { server: 'Kino', invited_by: 'Fabian', note: 'Viel Spaß', email: 'eva@example.com' },
      'POST /api/invites/inv1/accept': { token: 'tok-eva' },
    });
    expect(w.get('h1').text()).toBe('Join Kino');
    expect(w.text()).toContain('Fabian invited you: Viel Spaß.');
    expect((w.get('#a-mail').element as HTMLInputElement).value).toBe('eva@example.com');
    await w.get('#a-user').setValue('eva');
    await w.get('#a-pw3').setValue('geheim1');
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(sent('POST', '/api/invites/inv1/accept')).toEqual([{ username: 'eva', email: 'eva@example.com', password: 'geheim1' }]);
    expect(session.me).not.toBeNull();
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/'));
  });

  it('a name taken is said, and it can be tried again', async () => {
    const w = await open('/invite/inv1', { 'GET /api/invites/inv1': { server: 'Kino' }, 'POST /api/invites/inv1/accept': json({ error: 'That user name is taken' }, 409) });
    await w.get('form').trigger('submit');
    await flushPromises();
    expect(w.get('.err').text()).toBe('That user name is taken');
    expect(w.find('form').exists()).toBe(true);
  });

  it('an invite used up or unknown', async () => {
    const w = await open('/invite/gone', { 'GET /api/invites/gone': json({ error: 'This invite has been used.' }, 410) });
    expect(w.get('.err').text()).toBe('This invite has been used.');
    expect(w.find('form').exists()).toBe(false);
  });
});
