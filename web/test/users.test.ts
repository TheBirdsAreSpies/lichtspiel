// Users & invites (views/UsersView.vue) and who may see a library (components/AccessDialog.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import UsersView from '../src/views/UsersView.vue';
import AccessDialog from '../src/components/AccessDialog.vue';
import { fakeServer, json, type Answer, type Call } from './server';

const base = { allow_transcode: true, allow_delete: false, allow_download: false, max_age: null, block_unrated: false, home: false, has_pin: false, two_factor: false };
const USERS = { users: [
  { ...base, id: 1, username: 'owner', admin: true, allowed_sections: null },
  { ...base, id: 2, username: 'ben', display_name: 'Ben', email: 'ben@example.com', admin: false, allowed_sections: [2], max_age: 12, two_factor: true },
  { ...base, id: 3, username: 'kids', admin: false, allowed_sections: [], home: true, has_pin: true, screen_time: { minutes: 90, weekend_minutes: null, bedtime: '20:00', until: '07:00' } },
] };
const INVITES = { invites: [
  { code: 'a1', email: 'eva@example.com', note: 'Hallo', status: 'open', expires_at: 1798761600, allowed_sections: null, url: 'http://kino/#/invite/a1' },
  { code: 'b2', status: 'used', used_by: 'ben', allowed_sections: [1], url: 'http://kino/#/invite/b2' },
] };

let calls: Call[];
async function open(more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/users': USERS, 'GET /api/invites': INVITES, 'PATCH /api/users/2': {}, 'PATCH /api/users/3': {}, 'POST /api/users': {}, 'DELETE /api/users/2': {},
    'DELETE /api/invites/a1': {}, 'POST /api/invites': { url: 'http://kino/#/invite/c3', email: 'eva@example.com', note: 'Hallo', mailed: false }, ...more });
  const w = mount(UsersView, { global: { plugins: [router], stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
type W = VueWrapper;
const row = (w: W, name: string) => w.findAll('tr').find(r => r.find('td b').exists() && r.get('td b').text() === name)!;
const button = (w: W | ReturnType<W['get']>, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const sent = (method: string, path: string) => calls.filter(c => c.method === method && c.path === path).map(c => c.body);

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
  session.status = { name: 'Kino', version: '1', setup_needed: false, mail: false };
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => vi.unstubAllGlobals());

describe('the people', () => {
  it('each with what they may see and do', async () => {
    const w = await open();
    const cells = (name: string) => row(w, name).findAll('td');
    expect(cells('owner')[1].text()).toBe('all (admin)');
    expect(cells('Ben')[0].text()).toContain('ben@example.com');
    expect(cells('Ben')[0].text()).toContain('Two-step sign-in');
    expect(cells('Ben')[1].text()).toBe('Serien Change');
    expect(cells('kids')[1].text()).toBe('none Change');
    expect((cells('Ben')[6].get('select').element as HTMLSelectElement).value).toBe('12');
    expect(cells('kids')[7].text()).toContain('PIN 🔒');
  });
  it('the owner cannot take admin from themselves nor remove themselves', async () => {
    const w = await open();
    expect(row(w, 'owner').findAll('input[type=checkbox]')[0].attributes('disabled')).toBeDefined();
    expect(row(w, 'owner').text()).toContain('you');
    expect(row(w, 'owner').findAll('button').map(b => b.text())).not.toContain('Remove');
  });
  it('a tick or choice is sent at once', async () => {
    const w = await open();
    await row(w, 'Ben').findAll('td')[3].get('input').setValue(false);
    await row(w, 'Ben').findAll('td')[6].get('select').setValue('');
    await row(w, 'kids').findAll('td')[5].get('input').setValue(true);
    await flushPromises();
    expect(sent('PATCH', '/api/users/2')).toEqual([{ allow_transcode: false }, { max_age: null }]);
    expect(sent('PATCH', '/api/users/3')).toEqual([{ allow_download: true }]);
    expect(w.get('.toast').text()).toBe('Saved');
  });
  it('screen time: shown under parental controls, changed in its dialog', async () => {
    const w = await open();
    const cell = row(w, 'kids').findAll('td')[6];
    expect(cell.get('.screen-line').text()).toBe('Screen time: 1.5 h a day · bedtime 20:00–07:00 Change');
    expect(row(w, 'Ben').findAll('td')[6].get('.screen-line').text()).toContain('no limit');
    await cell.get('.screen-line button').trigger('click');
    const inputs = w.findAll('.form-grid input');
    expect((inputs[0].element as HTMLInputElement).value).toBe('90');
    await inputs[1].setValue('120');
    await inputs[3].setValue('');
    await button(w, 'Save').trigger('click');
    expect(w.text()).toContain('A bedtime needs both times, from and until');
    await inputs[2].setValue('');
    await button(w, 'Save').trigger('click');
    await flushPromises();
    expect(sent('PATCH', '/api/users/3')).toEqual([{ screen_time: { minutes: 90, weekend_minutes: 120, bedtime: '', until: '' } }]);
    expect(w.find('.form-grid').exists()).toBe(false);
  });
  it('a change the server refuses: its message, and the list as it is on the server', async () => {
    const w = await open({ 'PATCH /api/users/2': json({ error: 'An admin needs a PIN' }, 400) });
    await row(w, 'Ben').findAll('td')[2].get('input').setValue(true);
    await flushPromises();
    expect(w.get('.toast').text()).toBe('An admin needs a PIN');
    expect(calls.filter(c => c.path === '/api/users')).toHaveLength(2);
    expect((row(w, 'Ben').findAll('td')[2].get('input').element as HTMLInputElement).checked).toBe(false);
  });
  it('the libraries: some of them as numbers, or all', async () => {
    const w = await open();
    await button(row(w, 'Ben').findAll('td')[1], 'Change').trigger('click');
    const box = w.get('.modal');
    expect(box.findAll('input[type=checkbox]').map(i => (i.element as HTMLInputElement).checked)).toEqual([false, false, true]);
    await box.findAll('input[type=checkbox]')[1].setValue(true);
    await button(box, 'Save').trigger('click');
    await flushPromises();
    await button(row(w, 'kids').findAll('td')[1], 'Change').trigger('click');
    await w.get('.modal').findAll('input[type=checkbox]')[0].setValue(true);
    await button(w.get('.modal'), 'Save').trigger('click');
    await flushPromises();
    expect(sent('PATCH', '/api/users/2')).toEqual([{ allowed_sections: [2, 1] }]);
    expect(sent('PATCH', '/api/users/3')).toEqual([{ allowed_sections: null }]);
  });
  it('a PIN set or taken away, a new password', async () => {
    const w = await open();
    await button(row(w, 'kids'), 'PIN 🔒').trigger('click');
    await w.get('.modal input').setValue('');
    await button(w.get('.modal'), 'Save').trigger('click');
    await flushPromises();
    expect(w.get('.toast').text()).toBe('PIN removed');
    await button(row(w, 'Ben'), 'Password').trigger('click');
    expect(button(w.get('.modal'), 'Save').attributes('disabled')).toBeDefined();
    await w.get('.modal input').setValue(' geheim1 ');
    await w.get('.modal form').trigger('submit');
    await flushPromises();
    expect(sent('PATCH', '/api/users/3')).toEqual([{ pin: '' }]);
    expect(sent('PATCH', '/api/users/2')).toEqual([{ password: ' geheim1 ' }]);
    expect(w.get('.toast').text()).toBe('Password changed');
  });
  it('removing someone only with their name typed', async () => {
    const w = await open();
    await button(row(w, 'Ben'), 'Remove').trigger('click');
    const remove = () => w.get('.modal').findAll('button.danger')[0];
    expect(remove().attributes('disabled')).toBeDefined();
    await w.get('.modal input').setValue('Ben');
    expect(remove().attributes('disabled')).toBeDefined();
    await w.get('.modal input').setValue('ben');
    await remove().trigger('click');
    await flushPromises();
    expect(sent('DELETE', '/api/users/2')).toHaveLength(1);
    expect(w.find('.modal').exists()).toBe(false);
  });
  it('the two-step sign-in switched off after asking', async () => {
    const w = await open();
    await button(row(w, 'Ben'), 'Reset').trigger('click');
    expect(sent('PATCH', '/api/users/2')).toEqual([]);
    await button(w.get('.modal'), 'Switch off').trigger('click');
    await flushPromises();
    expect(sent('PATCH', '/api/users/2')).toEqual([{ reset_2fa: true }]);
  });
});

describe('adding someone', () => {
  it('a local user with some libraries', async () => {
    const w = await open();
    await w.get('#u-name').setValue('oma');
    await w.get('#u-pw').setValue('geheim1');
    await w.get('#u-home').setValue(true);
    const panel = w.findAll('section.panel')[0];
    await panel.findAll('.checks input')[0].setValue(false);
    await panel.findAll('.checks input')[2].setValue(false);
    await button(panel, 'Add user').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/users')).toEqual([{ username: 'oma', password: 'geheim1', admin: false, home: true, pin: '', allowed_sections: [1] }]);
    expect(w.get('.toast').text()).toBe('oma was added');
    expect((w.get('#u-name').element as HTMLInputElement).value).toBe('');
  });
  it("a local user the server refuses: its message, what was typed stays", async () => {
    const w = await open({ 'POST /api/users': json({ error: 'The name is taken' }, 409) });
    await w.get('#u-name').setValue('ben');
    await button(w.findAll('section.panel')[0], 'Add user').trigger('click');
    await flushPromises();
    expect(w.findAll('section.panel')[0].get('.err').text()).toBe('The name is taken');
    expect((w.get('#u-name').element as HTMLInputElement).value).toBe('ben');
  });
  it('an invite: the link to send, and an e-mail to open', async () => {
    const w = await open();
    await w.get('#i-mail').setValue('eva@example.com');
    await w.get('#i-note').setValue('Hallo');
    await w.get('#i-days').setValue('30');
    await button(w.findAll('section.panel')[1], 'Create invite link').trigger('click');
    await flushPromises();
    expect(sent('POST', '/api/invites')).toEqual([{ email: 'eva@example.com', note: 'Hallo', days: 30, admin: false, send_mail: false, lang: 'en' }]);
    const made = w.get('.panel.inner');
    expect(made.text()).toContain('Invite ready. Send this link:');
    expect((made.get('input').element as HTMLInputElement).value).toBe('http://kino/#/invite/c3');
    const href = made.get('a').attributes('href')!;
    expect(decodeURIComponent(href)).toBe('mailto:eva@example.com?subject=Invitation to Kino&body=Hallo\n\nJoin here: http://kino/#/invite/c3');
  });
  it('without a mail server no e-mail is sent; a mail that failed is said', async () => {
    const w = await open({ 'POST /api/invites': { url: 'http://kino/#/invite/c3', mail_error: 'The mail server did not answer' } });
    expect(w.find('#i-send').exists()).toBe(false);
    await button(w.findAll('section.panel')[1], 'Create invite link').trigger('click');
    await flushPromises();
    expect(w.get('.panel.inner .err').text()).toBe('The mail server did not answer');
  });
});

describe('the invites', () => {
  it('open, used, their libraries; an open one cancelled after asking', async () => {
    const w = await open();
    const rows = w.findAll('table')[1].findAll('tr').slice(1);
    expect(rows[0].findAll('td')[0].text()).toBe('eva@example.comHallo');
    expect(rows[0].findAll('td')[1].text()).toMatch(/^open until /);
    expect(rows[0].findAll('td')[2].text()).toBe('all');
    expect(rows[1].findAll('td')[1].text()).toBe('used by ben');
    expect(rows[1].findAll('td')[2].text()).toBe('Filme');
    expect(rows[1].findAll('td')[3].find('button').exists()).toBe(false);
    await button(rows[0], 'Cancel').trigger('click');
    expect(sent('DELETE', '/api/invites/a1')).toEqual([]);
    await w.get('.modal button.danger').trigger('click');
    await flushPromises();
    expect(sent('DELETE', '/api/invites/a1')).toHaveLength(1);
  });
});

describe('who may see a library', () => {
  it('ticks the people who may, and changes only those who changed', async () => {
    calls = fakeServer({ 'GET /api/users': USERS, 'PATCH /api/users/2': {}, 'PATCH /api/users/3': {} });
    const w = mount(AccessDialog, { props: { section: 1 }, global: { plugins: [router], stubs: { teleport: true } } });
    await flushPromises();
    expect(w.findAll('label').map(l => l.text())).toEqual(['Ben', 'kids']);
    expect(w.findAll('input').map(i => (i.element as HTMLInputElement).checked)).toEqual([false, false]);
    await w.findAll('input')[1].setValue(true);
    await w.get('button.primary').trigger('click');
    await flushPromises();
    expect(calls.filter(c => c.method === 'PATCH').map(c => [c.path, c.body])).toEqual([['/api/users/3', { allowed_sections: [1] }]]);
    expect(toastState.text).toBe('Saved');
  });
  it('taking it from someone who may see all: all the others stay', async () => {
    calls = fakeServer({ 'GET /api/users': { users: [{ id: 4, username: 'eva', admin: false, allowed_sections: null }] }, 'PATCH /api/users/4': {} });
    const w = mount(AccessDialog, { props: { section: 1 }, global: { plugins: [router], stubs: { teleport: true } } });
    await flushPromises();
    await w.get('input').setValue(false);
    await w.get('button.primary').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'PATCH')?.body).toEqual({ allowed_sections: [2] });
  });
});
