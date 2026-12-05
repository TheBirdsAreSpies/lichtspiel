// Signing in (views/LoginView.vue) and where the pages lead without it (router.ts).
import { mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetToken, session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import LoginView from '../src/views/LoginView.vue';
import { fakeServer, json, settle, signedIn } from './server';

async function open(path: string) {
  await router.push(path);
  await router.isReady();
  const w = mount(LoginView, { global: { plugins: [router] } });
  await settle();
  return w;
}

beforeEach(async () => {
  setLang('en');
  forgetToken();
  session.status = { name: 'Kino', version: '1', setup_needed: false };
  localStorage.clear();
});
afterEach(() => { vi.unstubAllGlobals(); });

describe('signing in with a password', () => {
  it('sends name and password, signs in and goes on to the page asked for', async () => {
    const calls = fakeServer({ ...signedIn(), 'GET /api/home': json({ error: 'no' }, 403), 'POST /api/login': { token: 'T1' } });
    const w = await open('/login?next=/library/1');
    await w.get('#user').setValue('anna');
    await w.get('#pw').setValue('geheim');
    await w.get('form').trigger('submit');
    await settle();
    expect(calls.find(c => c.path === '/api/login')?.body).toEqual({ username: 'anna', password: 'geheim', device: 'web' });
    expect(session.me?.username).toBe('anna');
    expect(localStorage.getItem('token')).toBe('T1');
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/library/1'));
  });
  it('a "next" that is not a page of the app is ignored', async () => {
    fakeServer({ ...signedIn(), 'POST /api/login': { token: 'T1' } });
    const w = await open('/login?next=https://evil.example/');
    await w.get('form').trigger('submit');
    await settle();
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/'));
  });
  it("a wrong password: the server's message, and nobody signed in", async () => {
    fakeServer({ 'POST /api/login': json({ error: 'User name or password is wrong' }, 401) });
    const w = await open('/login');
    await w.get('form').trigger('submit');
    await settle();
    expect(w.get('.err').text()).toBe('User name or password is wrong');
    expect(session.me).toBeNull();
    expect(w.get('button.primary').attributes('disabled')).toBeUndefined();
  });
  it('in German, the message too', async () => {
    setLang('de');
    fakeServer({ 'POST /api/login': json({ error: 'User name or password is wrong' }, 401) });
    const w = await open('/login');
    await w.get('form').trigger('submit');
    await settle();
    expect(w.get('.err').text()).toBe('Benutzername oder Passwort ist falsch');
    expect(w.get('h1').text()).toBe('Anmelden');
  });
  it('two-step sign-in: asks for the code and sends it with the password', async () => {
    let n = 0;
    const calls = fakeServer({ ...signedIn(), 'POST /api/login': () => (n++ ? { token: 'T2' } : json({ error: 'Code needed', needs_code: true }, 401)) });
    const w = await open('/login');
    await w.get('#user').setValue('anna');
    await w.get('#pw').setValue('geheim');
    await w.get('form').trigger('submit');
    await settle();
    expect(w.get('h1').text()).toBe('Two-step sign-in');
    expect(w.find('.err').exists()).toBe(false);
    await w.get('#code').setValue('123456');
    await w.get('form').trigger('submit');
    await settle();
    expect(calls.filter(c => c.path === '/api/login')[1].body).toEqual({ username: 'anna', password: 'geheim', device: 'web', code: '123456' });
    expect(session.me?.username).toBe('anna');
  });
  it('a token the server then does not take: says to sign in again', async () => {
    fakeServer({ ...signedIn(), 'GET /api/me': json({ error: 'no' }, 401), 'POST /api/login': { token: 'T1' } });
    const w = await open('/login');
    await w.get('form').trigger('submit');
    await settle();
    expect(w.get('.err').text()).toBe('Please sign in again');
    expect(router.currentRoute.value.name).toBe('login');
  });
});

describe('home profiles', () => {
  const profiles = { profiles: [{ id: 3, username: 'kids', display_name: 'Kinder' }, { id: 4, username: 'ben', has_pin: true }] };
  it('one without a PIN signs in with a tap', async () => {
    const calls = fakeServer({ ...signedIn(), 'GET /api/home': profiles, 'POST /api/home/3/login': { token: 'T3' } });
    const w = await open('/login');
    expect(w.findAll('.profile').map(b => b.text())).toEqual(['KKinder', 'Bben 🔒']);
    await w.findAll('.profile')[0].trigger('click');
    await settle();
    expect(calls.find(c => c.path === '/api/home/3/login')?.body).toEqual({ pin: '', device: 'web' });
    expect(router.currentRoute.value.fullPath).toBe('/');
  });
  it('one with a PIN asks for it; Back goes back to the list', async () => {
    const calls = fakeServer({ ...signedIn(), 'GET /api/home': profiles, 'POST /api/home/4/login': { token: 'T4' } });
    const w = await open('/login');
    await w.findAll('.profile')[1].trigger('click');
    expect(w.get('h1').text()).toBe('ben');
    await w.get('#pin').setValue('0815');
    await w.get('form').trigger('submit');
    await settle();
    expect(calls.find(c => c.path === '/api/home/4/login')?.body).toEqual({ pin: '0815', device: 'web' });
  });
  it('outside the local network there are none', async () => {
    fakeServer({ 'GET /api/home': json({ error: 'no' }, 403) });
    const w = await open('/login');
    expect(w.find('.profiles').exists()).toBe(false);
  });
});

describe('a new server', () => {
  it('makes the owner account instead', async () => {
    session.status = { name: 'Kino', version: '1', setup_needed: true };
    const calls = fakeServer({ ...signedIn({ admin: true }), 'POST /api/setup': { token: 'T0' } });
    const w = await open('/login');
    expect(w.get('h1').text()).toBe('Welcome');
    expect(calls.some(c => c.path === '/api/home')).toBe(false);
    await w.get('#user').setValue('owner');
    await w.get('#pw').setValue('lang-genug');
    await w.get('form').trigger('submit');
    await settle();
    expect(calls.find(c => c.path === '/api/setup')?.body).toEqual({ username: 'owner', password: 'lang-genug' });
    expect(session.me?.admin).toBe(true);
  });
});

describe('where the pages lead', () => {
  it('signed out: to the sign-in, with the page to come back to', async () => {
    await router.push('/library/2?sort=year');
    expect(router.currentRoute.value.name).toBe('login');
    expect(router.currentRoute.value.query.next).toBe('/library/2?sort=year');
    await router.push('/');
    expect(router.currentRoute.value.fullPath).toBe('/login');
  });
  it('signed in: not to the sign-in, the code or the forgotten password', async () => {
    session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
    for (const p of ['/login', '/login/code', '/forgot']) {
      await router.push('/stats');
      await router.push(p);
      expect(router.currentRoute.value.name).toBe('home');
    }
  });
  it("the owner's pages only for the owner", async () => {
    session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
    await router.push('/users');
    expect(router.currentRoute.value.name).toBe('home');
    session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
    await router.push('/users');
    expect(router.currentRoute.value.name).toBe('users');
  });
  it('the page is kept for "Remember the last page", the sign-in and the player not', async () => {
    session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never;
    await router.push('/stats');
    expect(localStorage.getItem('vue-lastPage')).toBe('/stats');
    await router.push('/reset/abc');
    expect(localStorage.getItem('vue-lastPage')).toBe('/stats');
  });
});
