// What the server does in the background (activity.ts), downloads (downloads.ts), the plugins' panels and the
// settings' search for plugins (plugins.ts), the app's look (look.ts).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Me } from '../src/api';
import { setLang } from '../src/i18n';
import { activity, cancelJob, poke } from '../src/activity';
import { dl, dlEstimate, dlQualityName, loadDlCount, saveFile, type DownloadList } from '../src/downloads';
import { loadPanels, panels, pluginMatches } from '../src/plugins';
import { applyLook } from '../src/look';
import { toastState } from '../src/toast';
import { fakeServer, settle } from './server';

const admin = { id: 1, username: 'anna', admin: true, prefs: {} } as unknown as Me;
beforeEach(() => { setLang('en'); localStorage.clear(); });
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); session.me = null; });

describe('what the server is doing', () => {
  const idle = { queued: 0, done: 0, playing: 2 };

  it('only for the owner', async () => {
    const calls = fakeServer({ 'GET /api/metadata/status': idle });
    session.me = { ...admin, admin: false };
    await poke();
    expect(calls).toHaveLength(0);
    expect(activity.busy).toBe(false);
  });

  it('scans, a job, details: each a line; done, the last message for a few seconds', async () => {
    vi.useFakeTimers();
    let st: Record<string, unknown> = {
      queued: 3, done: 5, working_on: 7, working_title: 'Heat', playing: 1,
      scanning: ['Filme', 'Serien'],
      scan_progress: [{ name: 'Filme', phase: 'reading', done: 25, total: 100, current: '/m/heat.mkv' }],
      job: { label: 'Optimizing', done: 9950, total: 10000, eta: null },
    };
    const calls = fakeServer({ 'GET /api/metadata/status': () => st });
    session.me = admin;
    await poke();
    expect(activity.lines.map(l => l.text)).toEqual([
      'Scanning Serien',
      'Scanning Filme: 25 of 100',
      'Optimizing: 99 %',  // not 100 % before it is done
      'Updating details: Heat · 3 left',
    ]);
    expect(activity.lines[1]).toMatchObject({ pct: 25, title: '/m/heat.mkv' });
    expect([activity.busy, activity.canCancel, activity.playing]).toEqual([true, true, 1]);
    // A scan alone can be cancelled as well.
    st = { queued: 0, done: 5, scanning: ['Serien'] };
    await poke();
    expect(activity.canCancel).toBe(true);
    calls.length = 1;
    // Busy: asked again in 3 seconds.
    st = { queued: 0, done: 6, last: { message: 'Scan finished', ok: true } };
    await vi.advanceTimersByTimeAsync(3000);
    expect(calls).toHaveLength(2);
    expect(activity.busy).toBe(false);
    expect(activity.last).toMatch(/^✓ /);
    expect(activity.playing).toBe(1);  // not given: left as it was
    const finished = activity.finished;
    expect(finished).toBeGreaterThan(0);
    await vi.advanceTimersByTimeAsync(8000);
    expect(activity.last).toBe('');
    // Idle: every 20 seconds.
    await vi.advanceTimersByTimeAsync(9000);
    expect(calls).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(11000);
    expect(calls).toHaveLength(3);
    vi.clearAllTimers();
  });

  it('a scan still looking through its folders, or finishing', async () => {
    vi.useFakeTimers();
    fakeServer({ 'GET /api/metadata/status': { queued: 0, done: 0, scan_progress: [
      { name: 'A' }, { name: 'B', done: 1200 }, { name: 'C', phase: 'finishing' },
    ], job: { label: 'Credits', done: 2, total: 9, eta: 90 } } });
    session.me = admin;
    await poke();
    expect(activity.lines.map(l => l.text)).toEqual([
      'Scanning A: looking through the folders',
      'Scanning B: looking through the folders, 1,200 videos found',
      'Scanning C: finishing',
      expect.stringMatching(/^Credits: 2 of 9 · /),
    ]);
    expect(activity.lines[0].pct).toBeUndefined();
    vi.clearAllTimers();
  });

  it('a server that does not answer is asked again later', async () => {
    vi.useFakeTimers();
    const calls = fakeServer({});
    session.me = admin;
    await poke();
    await vi.advanceTimersByTimeAsync(9999);
    expect(calls).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(calls).toHaveLength(2);
    vi.clearAllTimers();
  });

  it('stopping a job says so, or why not', async () => {
    vi.useFakeTimers();
    let calls = fakeServer({ 'POST /api/job/cancel': {}, 'GET /api/metadata/status': { queued: 0, done: 0 } });
    session.me = admin;
    await cancelJob();
    expect(toastState.text).toBe('Stopping after the current file…');
    expect(calls.map(c => c.path)).toContain('/api/metadata/status');
    calls = fakeServer({});
    await cancelJob();
    expect(toastState.text).toMatch(/not found/i);
    vi.clearAllTimers();
  });
});

describe('downloads', () => {
  it('the qualities in words, about how big a copy gets', () => {
    expect(dlQualityName('original')).toBe('Original quality');
    expect(dlQualityName('480p-1.5')).toBe('480p 1.5 Mbps');
    setLang('de');
    expect(dlQualityName('480p-1.5')).toBe('480p 1,5 Mbps');
    expect(dlQualityName('weird')).toBe('weird');
    // 2 Mbit/s picture + 160 kbit/s sound for an hour: 972 MB.
    expect(dlEstimate('720p-2', 3_600_000)).toBe(972_000_000);
    expect(dlEstimate('original', 3_600_000)).toBe(0);
    expect(dlEstimate('720p-2', 0)).toBe(0);
  });

  it('how many still convert, for those who may download', async () => {
    const calls = fakeServer({ 'GET /api/downloads': { downloads: [], allowed: true, queued: 2, converting: 1, ready: 4, failed: 0 } });
    session.me = { ...admin, can_download: false };
    dl.busy = 9;
    await loadDlCount();
    expect(dl.busy).toBe(0);
    expect(calls).toHaveLength(0);
    session.me = { ...admin, can_download: true };
    await loadDlCount();
    expect(dl.busy).toBe(3);
    // A list already at hand is not asked for again.
    await loadDlCount({ queued: 0, converting: 0 } as DownloadList);
    expect(dl.busy).toBe(0);
    expect(calls).toHaveLength(1);
    // An error leaves the number as it is.
    dl.busy = 5;
    fakeServer({});
    await loadDlCount();
    expect(dl.busy).toBe(5);
  });

  it('a ready file is saved with a hidden link and a ticket for that file only; the page stays', async () => {
    const calls = fakeServer({ 'GET /api/ticket': { ticket: 'f t', expires: Date.now() / 1000 + 3600 } });
    const clicked: { href: string, download: string, hidden: boolean, inPage: boolean }[] = [];
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
      clicked.push({ href: this.getAttribute('href') || '', download: this.getAttribute('download') ?? 'none', hidden: this.style.display === 'none', inPage: this.isConnected });
    });
    await saveFile('/api/downloads/5/file?part=2');
    click.mockRestore();
    expect(decodeURIComponent(calls[0].path)).toBe('/api/ticket?path=/api/downloads/5/file');
    expect(clicked).toEqual([{ href: '/api/downloads/5/file?part=2&ticket=f%20t', download: '', hidden: true, inPage: true }]);
    expect(document.querySelector('a[download]')).toBeNull();
  });
});

describe('plugins', () => {
  it("the panels; none when the server cannot say", async () => {
    fakeServer({ 'GET /api/plugins/panels': { panels: [{ id: 'wrapped', name: 'Wrapped', settings: true }] } });
    await loadPanels();
    expect([panels.list.length, panels.loaded]).toEqual([1, true]);
    fakeServer({});
    await loadPanels();
    expect(panels.list).toEqual([]);
  });

  it("the settings' search finds plugins by name, id and description, for the owner, asking once a minute", async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(10_000_000);
    const calls = fakeServer({ 'GET /api/plugins': { plugins: [
      { id: 'new-digest', name: 'New on Lichtspiel', description: 'A weekly e-mail', enabled: true },
      { id: 'smart-home', name: 'Smart home', enabled: false },
    ] } });
    expect(pluginMatches('mail')).toEqual([]);  // nobody signed in
    session.me = admin;
    expect(pluginMatches('  ')).toEqual([]);
    pluginMatches('x');
    await settle();
    expect(pluginMatches('MAIL').map(p => p.id)).toEqual(['new-digest']);
    expect(pluginMatches('smart-').map(p => p.id)).toEqual(['smart-home']);
    expect(calls).toHaveLength(1);
    vi.setSystemTime(10_000_000 + 60_001);
    pluginMatches('x');
    expect(calls).toHaveLength(2);
  });
});

describe('the look', () => {
  it("the account's choice, else this browser's, kept for the first paint", () => {
    const d = document.documentElement;
    localStorage.setItem('theme', 'light');
    applyLook();
    expect([d.dataset.theme, d.dataset.accent, d.dataset.wdim, d.dataset.wgray]).toEqual(['light', 'rose', '1', '0']);
    session.me = { ...admin, prefs: { theme: 'oled', accent: 'blue', watchedGray: '1' } };
    applyLook();
    expect([d.dataset.theme, d.dataset.accent, d.dataset.wgray]).toEqual(['oled', 'blue', '1']);
    expect([localStorage.getItem('theme'), localStorage.getItem('accent')]).toEqual(['oled', 'blue']);
    session.me = { ...admin, prefs: { theme: 'dark' } };
    applyLook();
    expect(d.dataset.theme).toBe('dark');
  });
});
