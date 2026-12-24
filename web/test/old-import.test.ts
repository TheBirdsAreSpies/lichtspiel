// Import from the old server (components/OldServerImport.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import OldServerImport from '../src/components/OldServerImport.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const PREVIEW = {
  db: '/old/library.db', warnings: ['The old server is still running'],
  libraries: [
    { name: 'Movies', type: 'movie', imported: true, folders: [{ old: '/data/Filme', suggested: '/media/Filme' }, { old: '/data/Kinder' }] },
    { name: 'Music', type: 'music', imported: false, folders: [{ old: '/data/Musik' }] },
  ],
  accounts: [{ id: 1, name: 'Fabian', owner: true, watched: 400 }, { id: 'x2', name: 'ben', watched: 20, suggested_user: 2 }, { id: 3, name: 'guest', watched: 1 }],
  counts: { items: 900, playlists: 4 },
};
async function open(routes: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/import/old-server': { detected: '/var/lib/old' }, 'GET /api/import/old-server/preview': PREVIEW,
    'GET /api/users': { users: [{ id: 1, username: 'anna' }, { id: 2, username: 'ben' }] }, 'GET /api/metadata/status': {}, ...routes });
  w = mount(OldServerImport, { global: { stubs: { teleport: true, FolderPicker: true } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('import from the old server', () => {
  it('a look inside: the folders of what is imported with their place here, whose watched state goes to whom', async () => {
    const w = await open();
    expect((w.get('#imp-db').element as HTMLInputElement).value).toBe('/var/lib/old');
    await button(w, 'Look inside').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path.includes('/preview'))?.path).toBe('/api/import/old-server/preview?db=%2Fvar%2Flib%2Fold');
    expect(w.findAll('.map input').map(i => (i.element as HTMLInputElement).value)).toEqual(['/media/Filme', '/data/Kinder']);
    expect(w.text()).toContain('The old server is still running');
    // The owner to oneself, a suggested one to that person, the rest skipped.
    expect(w.findAll('tr select').map(s => (s.element as HTMLSelectElement).value)).toEqual(['1', '2', '0']);
  });

  it('the import with the folders, the accounts not skipped and what to bring; then asked about until done', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    let running = false;
    const w = await open({ 'POST /api/import/old-server': () => { running = true; return {}; },
      'GET /api/import/old-server': () => ({ detected: '/var/lib/old', running, last: running ? null : { finished_at: 1_800_000_000, files: { found_here: 880, not_found: 20 } } }) });
    await button(w, 'Look inside').trigger('click');
    await flushPromises();
    await w.findAll('.map input')[1].setValue(' /media/Kinder ');
    await w.findAll('label').find(l => l.text().startsWith('Playlists'))!.get('input').setValue(false);
    await button(w, 'Import').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')?.body).toEqual({
      db: '/old/library.db', path_map: [{ from: '/data/Filme', to: '/media/Filme' }, { from: '/data/Kinder', to: '/media/Kinder' }],
      accounts: { 1: 1, x2: 2 }, libraries: true, watched: true, playlists: false, markers: true, details: true,
    });
    expect(toastState.text).toBe('Import started — progress is shown at the top');
    expect(button(w, 'Import').attributes('disabled')).toBeDefined();
    running = false;
    await vi.advanceTimersByTimeAsync(1500);
    await flushPromises();
    expect(toastState.text).toBe('Import finished');
  });

  it('a large database: asked again until it is read', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    let asked = 0;
    const w = await open({ 'GET /api/import/old-server/preview': () => (++asked < 3 ? json({ reading: true }, 202) : PREVIEW) });
    await button(w, 'Look inside').trigger('click');
    await flushPromises();
    expect(w.find('.map').exists()).toBe(false);
    expect(button(w, 'Look inside').attributes('disabled')).toBeDefined();
    for (let i = 0; i < 2; i++) { await vi.advanceTimersByTimeAsync(1000); await flushPromises(); }
    expect(asked).toBe(3);
    expect(w.findAll('.map').length).toBeGreaterThan(0);
    expect(button(w, 'Look inside').attributes('disabled')).toBeUndefined();
  });

  it('a folder that is no old server says why', async () => {
    const w = await open({ 'GET /api/import/old-server/preview': json({ error: 'No library database there' }, 400) });
    await w.get('#imp-db').setValue('/tmp');
    await button(w, 'Look inside').trigger('click');
    await flushPromises();
    expect(w.get('.err').text()).toBe('No library database there');
    expect(button(w, 'Look inside').attributes('disabled')).toBeUndefined();
  });

  it('an import running when the page opens is followed; leaving stops that', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    const w = await open({ 'GET /api/import/old-server': { detected: '', running: true } });
    await vi.advanceTimersByTimeAsync(1500);
    const n = calls.length;
    w.unmount();
    await vi.advanceTimersByTimeAsync(15000);
    expect(calls.length).toBe(n);
  });
});
