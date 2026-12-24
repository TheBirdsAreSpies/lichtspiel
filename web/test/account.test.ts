// Settings → Account and Playback (components/settings/AccountPanel.vue, PlaybackPanel.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { lang, setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import AccountPanel from '../src/components/settings/AccountPanel.vue';
import PlaybackPanel from '../src/components/settings/PlaybackPanel.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
async function open(c: object, routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'POST /api/me/prefs': {}, ...routes });
  w = mount(c as never, { attachTo: document.body });
  await flushPromises();
  return w;
}
const sent = (path: string) => calls.filter(c => c.path === path).map(c => c.body);

beforeEach(() => {
  setLang('en');
  localStorage.clear(); sessionStorage.clear();
  session.token = 'tok';
  session.me = { id: 1, username: 'anna', full_name: 'Anna', email: 'a@example.com', admin: false, prefs: { theme: 'dark' } } as never;
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); setLang('en'); });

describe('account', () => {
  it('name and address saved; the name shown is the new one', async () => {
    const w = await open(AccountPanel, { 'POST /api/me/profile': { full_name: 'Anna B', email: 'b@example.com' } });
    expect((w.get('#s-name').element as HTMLInputElement).value).toBe('Anna');
    await w.get('#s-name').setValue('Anna B');
    await w.findAll('button').find(b => b.text() === 'Save')!.trigger('click');
    await flushPromises();
    expect(sent('/api/me/profile')).toEqual([{ full_name: 'Anna B', email: 'a@example.com' }]);
    expect(session.me!.display_name).toBe('Anna B');
    expect(w.get('.ok-msg').text()).toBe('Saved');
  });

  it('a setting is saved with the account; the one stored shows', async () => {
    const w = await open(AccountPanel);
    expect((w.get('#s-theme').element as HTMLSelectElement).value).toBe('dark');
    expect((w.get('#s-splitSeasons').element as HTMLSelectElement).value).toBe('0');
    await w.get('#s-splitSeasons').setValue('1');
    await flushPromises();
    expect(sent('/api/me/prefs')).toEqual([{ splitSeasons: '1' }]);
    expect(session.me!.prefs!.splitSeasons).toBe('1');
    expect(toastState.text).toBe('Saved');
  });

  it('the language at once and with the account', async () => {
    const w = await open(AccountPanel);
    await w.get('#s-lang').setValue('de');
    await flushPromises();
    expect(lang.value).toBe('de');
    expect(sent('/api/me/prefs')).toEqual([{ lang: 'de' }]);
    expect(w.text()).toContain('Passwort');
  });

  it('signing in automatically or only until the browser is closed', async () => {
    localStorage.setItem('token', 'tok');
    const w = await open(AccountPanel);
    await w.get('#s-keep').setValue('0');
    expect(localStorage.getItem('token')).toBeNull();
    expect(sessionStorage.getItem('token')).toBe('tok');
    expect(localStorage.getItem('autoLogin')).toBe('0');
    await w.get('#s-keep').setValue('1');
    expect(localStorage.getItem('token')).toBe('tok');
    expect(sessionStorage.getItem('token')).toBeNull();
  });

  it('a new password twice the same, else not sent; a wrong old one is said', async () => {
    let w = await open(AccountPanel, { 'POST /api/me/password': {} });
    const button = () => w.findAll('button').find(b => b.text() === 'Change my password')!;
    await w.get('#s-old').setValue('alt');
    await w.get('#s-new').setValue('kurz');
    await w.get('#s-new2').setValue('kurz');
    expect(button().attributes('disabled')).toBeDefined();
    await w.get('#s-new').setValue('geheim1');
    await w.get('#s-new2').setValue('geheim2');
    await button().trigger('click');
    await flushPromises();
    expect(w.findAll('.err').map(e => e.text())).toContain('The two new passwords are not the same.');
    expect(sent('/api/me/password')).toEqual([]);
    await w.get('#s-new2').setValue('geheim1');
    await button().trigger('click');
    await flushPromises();
    expect(sent('/api/me/password')).toEqual([{ old: 'alt', new: 'geheim1' }]);
    expect((w.get('#s-old').element as HTMLInputElement).value).toBe('');
    expect(w.text()).toContain('Password changed');
    w.unmount();
    w = await open(AccountPanel, { 'POST /api/me/password': json({ error: 'The current password is wrong' }, 403) });
    await w.get('#s-old').setValue('falsch');
    await w.get('#s-new').setValue('geheim1');
    await w.get('#s-new2').setValue('geheim1');
    await button().trigger('click');
    await flushPromises();
    expect(w.findAll('.err').map(e => e.text())).toContain('The current password is wrong');
  });

  it('two-step sign-in: set up with the picture and a code, switched off with password and code', async () => {
    let on = false;
    const w = await open(AccountPanel, {
      'POST /api/me/2fa/setup': { secret: 'ABCD', uri: 'otpauth://totp/x', qr: '<svg class="q"></svg>' },
      'POST /api/me/2fa/enable': (c: Call) => ((c.body as { code: string }).code === '123456' ? ((on = true), {}) : json({ error: 'Wrong code' }, 400)),
      'POST /api/me/2fa/disable': () => ((on = false), {}),
      'GET /api/me': () => ({ id: 1, username: 'anna', two_factor: on }),
    });
    await w.findAll('button').find(b => b.text() === 'Set up')!.trigger('click');
    await flushPromises();
    expect(w.find('.qr svg.q').exists()).toBe(true);
    expect(w.get('.secret').text()).toBe('ABCD');
    await w.get('#s-code').setValue('111111');
    (w.get('#s-code').element as HTMLInputElement).form!.dispatchEvent(new Event('submit'));
    await flushPromises();
    expect(w.findAll('.err').map(e => e.text())).toContain('Wrong code');
    await w.get('#s-code').setValue(' 123456 ');
    (w.get('#s-code').element as HTMLInputElement).form!.dispatchEvent(new Event('submit'));
    await flushPromises();
    expect(sent('/api/me/2fa/enable').at(-1)).toEqual({ code: '123456' });
    expect(w.text()).toContain('Two-step sign-in is on.');
    expect(session.me!.two_factor).toBe(true);
    await w.findAll('button').find(b => b.text() === 'Switch off')!.trigger('click');
    await w.get('#s-offpw').setValue('geheim');
    await w.get('#s-offcode').setValue('654321');
    (w.get('#s-offpw').element as HTMLInputElement).form!.dispatchEvent(new Event('submit'));
    await flushPromises();
    expect(sent('/api/me/2fa/disable')).toEqual([{ password: 'geheim', code: '654321' }]);
    expect(w.text()).not.toContain('Two-step sign-in is on.');
    expect(w.findAll('button').some(b => b.text() === 'Set up')).toBe(true);
  });
});

describe('playback', () => {
  it('each choice saved at once with the classic names; a refusal is said', async () => {
    let w = await open(PlaybackPanel);
    const selects = w.findAll('select');
    expect(selects.length).toBeGreaterThan(10);
    const quality = selects.find(s => s.findAll('option').some(o => o.attributes('value') === '720p-4'))!;
    expect((quality.element as HTMLSelectElement).value).toBe('original');
    await quality.setValue('720p-4');
    await flushPromises();
    expect(sent('/api/me/prefs')).toEqual([{ quality: '720p-4' }]);
    expect(session.me!.prefs!.quality).toBe('720p-4');
    // The languages by their own names.
    const subLang = selects.find(s => s.findAll('option').some(o => o.attributes('value') === 'ja'))!;
    expect(subLang.findAll('option').map(o => o.text())).toContain('Japanese');
    w.unmount();
    w = await open(PlaybackPanel, { 'POST /api/me/prefs': json({ error: 'Server error' }, 500) });
    await w.findAll('select')[0].setValue('1080p-8');
    await flushPromises();
    expect(w.get('.err').text()).toBe('Server error');
  });
});
