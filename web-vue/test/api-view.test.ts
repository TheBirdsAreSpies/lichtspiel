// The API page (views/ApiView.vue) and one address opened (components/ApiRoute.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import ApiView from '../src/views/ApiView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const DOCS = { auth: 'X-Token', groups: [
  { name: 'Library', routes: [
    { method: 'GET', path: '/library/sections', description: 'All libraries', example: '/library/sections', try: true, returns: { MediaContainer: {} } },
    { method: 'GET', path: '/library/metadata/{id}', description: 'One title', try: true, params: { includeChildren: 'with its seasons' } },
  ] },
  { name: 'Users', routes: [
    { method: 'POST', path: '/api/users', description: 'Add a person', auth: 'admin', body: { username: 'eva' }, also: ['/api/v1/users'] },
  ] },
] };
const TOKENS = { tokens: [{ id: 't1', device: 'Firefox', created_at: 100, current: true }, { id: 't2', device: 'backup', created_at: 200 }] };
async function open(routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/docs': DOCS, 'GET /api/tokens': TOKENS, 'GET /api/filters': { fields: [{ field: 'year' }], url_shortcuts: {} }, 'GET /api/ticket': { ticket: 'tk', expires: 9e9 }, ...routes });
  w = mount(ApiView, { props: { embedded: true }, global: { stubs: { teleport: true,
    AskDialog: { emits: ['done'], template: '<div class="ask"><button class="ok" @click="$emit(\'done\', \'backup\')">ok</button></div>' } } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const paths = (w: VueWrapper) => w.findAll('.api-row .api-p').map(p => p.text());

beforeEach(() => { setLang('en'); localStorage.clear(); session.token = 'my-token'; session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('the API page', () => {
  it('your token only on request; every address by group with how many', async () => {
    const w = await open();
    expect(w.text()).not.toContain('my-token');
    await button(w, 'Show').trigger('click');
    expect(w.text()).toContain('my-token');
    expect(w.findAll('summary').map(s => s.text())).toEqual(['Library · 2', 'Users · 1']);
    expect(paths(w)).toEqual(['/library/sections', '/library/metadata/{id}', '/api/users']);
  });

  it('the search finds by address, words, parameters and other addresses; nothing found', async () => {
    const w = await open();
    await w.get('input[type=search]').setValue('includechildren');
    expect(paths(w)).toEqual(['/library/metadata/{id}']);
    expect(w.findAll('details').every(d => (d.element as HTMLDetailsElement).open)).toBe(true);
    await w.get('input[type=search]').setValue('/api/v1');
    expect(paths(w)).toEqual(['/api/users']);
    await w.get('input[type=search]').setValue('nonsense');
    expect(w.text()).toContain('Nothing found.');
  });

  it('an address opened: who may call it, the body, the call as curl', async () => {
    const w = await open();
    await w.findAll('.api-row')[2].trigger('click');
    const d = w.get('.api-detail');
    expect(d.get('.tag').text()).toBe('Admins only');
    expect(d.text()).toContain('/api/v1/users');
    expect(d.findAll('pre').at(-1)!.text()).toBe(`curl -X POST -H "X-Token: <token>" -H "Content-Type: application/json" -d '{"username":"eva"}' "${location.origin}/api/users"`);
    await w.findAll('.api-row')[2].trigger('click');
    expect(w.find('.api-detail').exists()).toBe(false);
  });

  it('"Try it" sends the address with this browser\'s token and shows the answer', async () => {
    const w = await open({ 'GET /library/sections': { MediaContainer: { size: 2 } }, 'GET /library/metadata/{id}': json({ error: 'Not found' }, 404) });
    await w.findAll('.api-row')[0].trigger('click');
    await button(w, 'Send').trigger('click');
    await flushPromises();
    const sent = vi.mocked(fetch).mock.calls.find(c => c[0] === '/library/sections')!;
    expect((sent[1]!.headers as Record<string, string>)['X-Token']).toBe('my-token');
    expect(w.get('.api-try').element.parentElement!.textContent).toContain('"size": 2');
    expect(w.text()).toMatch(/200 · application\/json · \d+ bytes · \d+ ms/);
    // An address with a part in braces asks for a real value first.
    await w.findAll('.api-row')[1].trigger('click');
    expect(w.text()).toContain('Put real values in place of the parts in braces first');
  });

  it('a new token for a script shown once; another one revoked after asking; rotated', async () => {
    let list = TOKENS;
    const w = await open({
      'GET /api/tokens': () => list,
      'POST /api/tokens': { token: 'script-token' },
      'DELETE /api/tokens/t2': {},
      'POST /api/tokens/rotate': { token: 'new-token', revoked: 3 },
    });
    await button(w, 'New token for a script').trigger('click');
    await w.get('.ask .ok').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST' && c.path === '/api/tokens')?.body).toEqual({ device: 'backup' });
    expect((w.get('.modal input').element as HTMLInputElement).value).toBe('script-token');
    await button(w, 'Done').trigger('click');
    list = { tokens: [TOKENS.tokens[0]] };
    await button(w, 'Revoke').trigger('click');
    await button(w, 'Revoke').trigger('click');
    await flushPromises();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/tokens/t2')).toBe(true);
    expect(toastState.text).toBe('Token revoked');
    await button(w, 'Rotate and sign out everywhere else').trigger('click');
    await button(w, 'Rotate token').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/tokens/rotate')?.body).toEqual({ all: true });
    expect(session.token).toBe('new-token');
    expect(toastState.text).toBe('New token made; 2 other sign-in(s) ended');
  });

  it('the docs refused', async () => {
    const w = await open({ 'GET /api/docs': json({ error: 'Admins only' }, 403) });
    expect(w.get('.err').text()).toBe('Admins only');
  });
});
