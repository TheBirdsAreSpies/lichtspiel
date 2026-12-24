// Server settings → Maintenance (components/MaintenancePanel.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { toastState } from '../src/toast';
import MaintenancePanel from '../src/components/MaintenancePanel.vue';
import { fakeServer, json, signedIn, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const BASE = {
  ...signedIn({ admin: true }),
  'GET /api/settings': { settings: { maintenance_last: { backup: 1_700_000_000 } } },
  'GET /api/maintenance/backups': { backups: [{ name: 'lichtspiel-2026-12-01.db', time: 1_700_000_000, size: 5_452_595 }] },
  'GET /api/optimized': { items: [{ id: 7, title: 'Heat', quality: 'tv', size: 2e9 }] },
  'GET /api/log': { lines: [{ t: 1_700_000_000, msg: 'Backup saved' }] },
};
async function open(routes: Record<string, Answer> = {}) {
  calls = fakeServer({ ...BASE, ...routes });
  w = mount(MaintenancePanel, { global: { stubs: { teleport: true } } });
  await flushPromises();
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;

beforeEach(() => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('maintenance', () => {
  it('the backups with their size; one put back only after asking, then the app starts again', async () => {
    const w = await open({ 'POST /api/maintenance/restore': {} });
    expect(w.get('table.backups').text()).toContain('5.2 MB');
    expect(w.text()).toContain('Last backup:');
    await button(w, 'Restore').trigger('click');
    expect(calls.some(c => c.path === '/api/maintenance/restore')).toBe(false);
    await button(w, 'Restore').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/maintenance/restore')?.body).toEqual({ name: 'lichtspiel-2026-12-01.db' });
    expect(toastState.text).toBe('Backup restored');
    expect(calls.some(c => c.path === '/api/status')).toBe(true);  // (the app starts again)
  });

  it('a backup now: where it went, and the list again', async () => {
    const w = await open({ 'POST /api/maintenance/backup': { path: '/backups/x.db' } });
    const before = calls.filter(c => c.path === '/api/maintenance/backups').length;
    await button(w, 'Back up now').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Backup saved: /backups/x.db');
    expect(calls.filter(c => c.path === '/api/maintenance/backups').length).toBe(before + 1);
  });

  it('no backups yet; nothing logged', async () => {
    const w = await open({ 'GET /api/settings': { settings: {} }, 'GET /api/maintenance/backups': { backups: [] }, 'GET /api/log': { lines: [] } });
    expect(w.text()).toContain('No backup yet.');
    expect(w.text()).toContain('There are no backups in the backup folder yet.');
    expect(w.get('pre.log').text()).toBe('Nothing has been logged yet.');
  });

  it('the log: the last 200 lines with their time', async () => {
    const lines = Array.from({ length: 250 }, (_, i) => ({ t: 1_700_000_000 + i, msg: 'line ' + i }));
    const w = await open({ 'GET /api/log': { lines } });
    const shown = w.get('pre.log').text().split('\n');
    expect(shown).toHaveLength(200);
    expect(shown[0].endsWith('  line 50')).toBe(true);
    expect(shown.at(-1)!.endsWith('  line 249')).toBe(true);
  });

  it('optimized versions all deleted after asking', async () => {
    let items = BASE['GET /api/optimized'].items;
    const w = await open({ 'GET /api/optimized': () => ({ items }), 'DELETE /api/optimized': () => { items = []; return { removed: 1 }; } });
    await button(w, 'Delete all optimized versions').trigger('click');
    await button(w, 'Delete').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('1 optimized version(s) deleted');
    expect(w.findAll('button').some(b => b.text() === 'Delete all optimized versions')).toBe(false);
  });

  it('troubleshooting: what was done said in sizes; theme music started or nothing left; a refusal', async () => {
    let w = await open({
      'POST /api/maintenance/optimize': { before: 10_485_760, after: 5_242_880 },
      'POST /api/maintenance/cleanup': { freed: 2048, transcodes_kept: true },
      'POST /api/maintenance/themes': { started: false, shows: 0 },
    });
    await button(w, 'Optimize').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Optimized: 10.0 MB → 5.0 MB');
    await button(w, 'Clean up').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('2 KB freed — conversions in use were kept');
    await button(w, 'Cut now').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Every show with a found intro has its theme music already');
    w.unmount();
    w = await open({ 'POST /api/maintenance/cleanup': json({ error: 'Busy' }, 409) });
    await button(w, 'Clean up').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Busy');
  });
});
