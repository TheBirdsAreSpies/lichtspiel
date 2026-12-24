// The dashboard (views/DashboardView.vue) beyond dashboard.test.ts: a quiet server (nothing playing, nothing
// converted, no disks), sound converted on the helper, the users' table, the charts per System / Lichtspiel and
// their units, the history per week, in hours, for one person, and its empty and failed states.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import DashboardView from '../src/views/DashboardView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const lines: { fmt: (v: number, full?: boolean) => string, series: { name: string, values: (number | null)[] }[], max?: number | null, dates?: boolean }[] = [];
const bars: { buckets: { tip?: string, parts: Record<string, number> }[], fmt: (v: number, full?: boolean) => string }[] = [];
const global = {
  plugins: [router],
  stubs: {
    teleport: true,
    LineChart: { props: ['series', 'times', 'max', 'fmt', 'dates', 'unit'], setup(p: never) { lines.push(p); }, template: '<div class="line-chart"></div>' },
    BarChart: { props: ['buckets', 'keys', 'fmt'], setup(p: never) { bars.push(p); }, template: '<div class="bar-chart"></div>' },
  },
};
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const tile = (w: VueWrapper, label: string) => w.findAll('.tile').find(x => x.get('.lbl').text() === label)!;
const panel = (w: VueWrapper, title: string) => w.findAll('.panel').find(p => p.text().startsWith(title))!;

const now = () => Date.now() / 1000;
const QUIET = {
  now: 1_000_000, started_at: 1_000_000 - 600, version: '1.2', build: 'abc123', bytes_sent: 0, sample_seconds: 10, cores: 8, active_seconds: 300,
  playing: [], users: [
    { id: 1, username: 'anna', admin: true, active: true, last_seen: 1_000_000 - 120, client: 'Firefox', ip: '192.168.1.5', last_play: 999_000 },
    { id: 2, username: 'ben', active: false },
  ],
  current: { cpu: 3, cpu_server: null },
};
const HISTORY = { plays: [], size: 0, minutes: 0, titles: [], users: [], recent: [] };

let w: VueWrapper | null = null;
async function open(more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/dashboard': QUIET, 'GET /api/dashboard/stats': { samples: [] }, 'GET /api/dashboard/history': HISTORY, ...more });
  lines.length = 0; bars.length = 0;
  w = mount(DashboardView, { global: global as never });
  await flushPromises();
  return w;
}

beforeEach(() => {
  setLang('en');
  localStorage.clear();
  session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
});
afterEach(() => { w?.unmount(); w = null; vi.useRealTimers(); });

describe('the dashboard, the rest', () => {
  it('a quiet server: nothing playing or converted, no bandwidth, the processor without its own share, no memory, no disks', async () => {
    const w = await open();
    expect(w.get('.dash-head .dim').text()).toContain('version 1.2 (abc123)');
    expect(tile(w, 'Playing now').get('.note').text()).toBe('none converted');
    expect(tile(w, 'Bandwidth').get('.note').text()).toBe('sent to players right now');
    expect(tile(w, 'Processor').get('.note').text()).toBe('8 cores');
    expect(tile(w, 'Memory').get('.val').text()).toBe('–');
    expect(tile(w, 'Memory').get('.note').text()).toBe('–');
    expect(w.findAll('.tile').some(t => t.text().startsWith('Disk space'))).toBe(false);
    expect(w.text()).toContain('Nothing is playing right now.');
  });

  it('the users: who is the owner, active or away, where last seen, what they last watched', async () => {
    const w = await open();
    const rows = w.findAll('table tr').slice(1).map(r => r.findAll('td').map(c => c.text()));
    expect(rows[0][0]).toBe('annaAdmin');
    expect(rows[0][1]).toBe('active');
    expect(rows[0][2]).toBe('2 min ago');
    expect(rows[0].slice(3, 7)).toEqual(['Firefox', '192.168.1.5', '–', '–']);
    expect(rows[0][7]).not.toBe('–');
    expect(rows[1].slice(1, 4)).toEqual(['away', 'not since the start', '–']);
    expect(rows[1][7]).toBe('–');
  });

  it('converted sound, a picture converted on the helper, an unknown language; a show\'s episode without its show', async () => {
    const w = await open({ 'GET /api/dashboard': { ...QUIET, max_transcodes: 0, playing: [
      { id: 7, type: 'movie', title: 'Heat', user_id: 2, method: 'transcode', offset: 0, state: 'playing',
        video: { height: 1080, codec: 'h264', action: 'transcode', out_height: 480, out_codec: 'h264', helper: true },
        audio: { title: 'Kommentar', codec: 'truehd', channels: 8, action: 'transcode', out_codec: 'aac', out_channels: 2 } },
      { id: 8, type: 'episode', title: 'Pilot', user_id: 1, method: 'remux', offset: 0, state: 'playing', audio: { codec: 'xyz', channels: 3 } },
      { id: 9, type: 'movie', user_id: 1, method: 'direct', offset: 0, video: { height: 400, codec: 'mpeg4' } },
    ] } });
    const [heat, pilot, gone] = w.findAll('.np');
    expect(tile(w, 'Playing now').get('.note').text()).toBe('1 of them converted');
    expect(heat.text()).toContain('1080p (H.264) → 480p (H.264) — Transcode · on the transcode helper');
    expect(heat.text()).toContain('Kommentar (TrueHD 7.1) → AAC Stereo — Transcode');
    expect(heat.get('.np-who').text()).toBe('?Transcode');
    expect(heat.text()).toContain('Remote — ');
    expect(heat.find('.np-prog .dim').exists()).toBe(false);  // no length: no times
    expect(pilot.get('.np-method').text()).toBe('Direct stream');
    expect(pilot.text()).toContain('Unknown (XYZ 2.1) — Direct');
    expect(pilot.get('.dim').text()).toBe('S0 E0 · Pilot');
    expect(gone.get('b').text()).toBe('(removed)');
    expect(gone.text()).toContain('SD (MPEG-4) — Direct');
  });

  it('stopping called off sends nothing', async () => {
    const w = await open({ 'GET /api/dashboard': { ...QUIET, playing: [{ id: 7, type: 'movie', title: 'Heat', user_id: 2, offset: 0 }] } });
    await w.get('.np-stop').trigger('click');
    expect(w.get('.modal').text()).toContain('“Heat” stops for ? right away.');
    await button(w, 'Cancel').trigger('click');
    expect(w.find('.modal').exists()).toBe(false);
    expect(calls.some(c => c.method === 'POST')).toBe(false);
  });

  it('the processor and memory per System or Lichtspiel, kept; bandwidth in kbit/s; dates over more than a day and a half', async () => {
    const w = await open({ 'GET /api/dashboard/stats': { samples: [
      { at: 0, out_bps: 2_000, cpu: 20, cpu_server: 5, mem_used: 2e9, mem_server: 1e9 },
      { at: 200_000, out_bps: 100 },
    ] } });
    let bw = lines.find(l => l.series.some(s => s.name === 'Remote'))!;
    expect(bw.fmt(16, true)).toBe('16 kbit/s');
    expect(bw.fmt(1.5)).toBe('1.5');
    expect(bw.dates).toBe(true);
    expect(w.findAll('.ch-title').find(c => c.text().startsWith('Bandwidth'))!.text()).toContain('Real time · kbit/s');
    const cpuSeg = w.findAll('.panel').find(p => p.text().startsWith('Processor'))!;
    await cpuSeg.findAll('button').find(b => b.text() === 'Lichtspiel')!.trigger('click');
    expect(localStorage.getItem('vue-dashCpu')).toBe('server');
    // (The charts' props follow: the second chart is the processor's, the third the memory's.)
    const cpu = lines[1];
    expect(cpu.series.map(s => s.name)).toEqual(['Lichtspiel']);
    expect(cpu.max).toBeNull();
    const memSeg = w.findAll('.panel').find(p => p.text().startsWith('Memory'))!;
    await memSeg.findAll('button').find(b => b.text() === 'System')!.trigger('click');
    expect(localStorage.getItem('vue-dashMem')).toBe('system');
    const mem = lines[2];
    expect(mem.series.map(s => s.name)).toEqual(['System']);
    expect(mem.fmt(2.5, true)).toBe('2.5 GB');
    // Tiny amounts: bit/s; nothing at all as well.
    w.unmount();
    await open({ 'GET /api/dashboard/stats': { samples: [{ at: 0, out_bps: 10 }] } });
    bw = lines.find(l => l.series.some(s => s.name === 'Remote'))!;
    expect(bw.fmt(80, true)).toBe('80 bit/s');
  });

  it('the history: a year per week, in hours, for one person; its lists', async () => {
    const w = await open({ 'GET /api/dashboard/history': {
      plays: [[now() - 3600, 7, 'movie', 90], [now() - 86400 * 20, 8, 'other', 30]], size: 2, minutes: 120,
      titles: [{ id: 7, title: 'Heat', year: 1995, type: 'movie', plays: 1 }, { id: 9, type: 'show', plays: 4 }],
      users: [{ username: 'ben', display_name: 'Ben', plays: 2, minutes: 120 }],
      recent: [{ at: now() - 3600, user: 'ben', item: { id: 7, type: 'movie', title: 'Heat' }, minutes: 90, live: true }, { at: now() - 7200, item: { id: 99, type: 'movie' }, minutes: 0, manual: true }],
    } });
    await button(w, '1 year').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/dashboard/history?days=365');
    await button(w, 'Hours').trigger('click');
    const hist = bars.at(-1)!;
    expect(hist.buckets[0].tip).toMatch(/^Week of /);
    expect(hist.buckets.reduce((a, b) => a + b.parts.movie + b.parts.other, 0)).toBe(2);
    expect(hist.fmt(1.5, true)).toBe('1.5 h');
    expect(w.text()).toContain('Hours watched per week');
    expect(panel(w, 'Most played').text()).toContain('1995');
    expect(panel(w, 'Most played').text()).toContain('(removed)TV show4×');
    expect(panel(w, 'Top users').text()).toContain('Ben2 viewings · 2 h 0 min watched');
    const recent = panel(w, 'Latest viewings').findAll('tr').slice(1).map(r => r.findAll('td').map(c => c.text()));
    expect(recent[0].slice(1)).toEqual(['ben', 'Heat', '1 h 30 min · playing now']);
    expect(recent[1].slice(1)).toEqual(['?', '(removed)', 'marked by hand']);
    await w.findAll('select').at(-1)!.setValue('2');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/dashboard/history?days=365&user=2');
  });

  it('an empty history says so in each list; a failed one says why', async () => {
    let w = await open();
    for (const p of ['Most played', 'Top users', 'Latest viewings']) expect(panel(w, p).text(), p).toContain('No viewings in this time.');
    expect(w.text()).toContain('0 viewings · 0 min watched');
    w.unmount();
    w = await open({ 'GET /api/dashboard/history': json({ error: 'History unavailable' }, 500) });
    expect(w.findAll('.err').map(e => e.text())).toContain('History unavailable');
  });

  it('the live numbers follow every sample; a longer range waits a minute; it all stops when the page goes', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval', 'setTimeout', 'clearTimeout'] });
    localStorage.setItem('vue-dashRange', '7d');
    const w = await open();
    const asked = (p: string) => calls.filter(c => c.path.startsWith(p)).length;
    expect(asked('/api/dashboard/stats')).toBe(1);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(asked('/api/dashboard?') + calls.filter(c => c.path === '/api/dashboard').length).toBe(2);
    expect(asked('/api/dashboard/stats')).toBe(1);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(asked('/api/dashboard/stats')).toBe(2);
    w.unmount();
    const before = calls.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(calls.length).toBe(before);
  });
});
