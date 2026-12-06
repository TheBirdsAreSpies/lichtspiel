// The dashboard (views/DashboardView.vue): the tiles, what plays now and stopping it, the charts, the history.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import DashboardView from '../src/views/DashboardView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
const lines: { fmt: (v: number, full?: boolean) => string, series: { name: string, values: (number | null)[] }[], max?: number | null }[] = [];
const bars: { buckets: { parts: Record<string, number> }[] }[] = [];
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

const PLAYING = [
  { id: 7, type: 'movie', title: 'Heat', year: 1995, user: 'ben', user_id: 2, client: 'Chrome', local: false, ip: '1.2.3.4', out_bps: 8_000_000, method: 'transcode', height: 720,
    state: 'playing', offset: 600_000, duration: 6_000_000,
    video: { height: 2160, codec: 'hevc', profile: 'Main 10', hdr: true, action: 'transcode', out_height: 720, out_codec: 'h264', hw: true },
    audio: { language: 'de', codec: 'eac3', channels: 6, action: 'copy' } },
  { id: 33, type: 'episode', title: 'Tabula Rasa', grandparentTitle: 'Lost', parentIndex: 1, index: 3, user: 'anna', user_id: 1, local: true, method: 'direct', state: 'paused', offset: 60_000, duration: 2_700_000 },
];
const DASH = {
  now: 1_000_000, started_at: 1_000_000 - 90_000, version: '1.2', bytes_sent: 5e9, sample_seconds: 10, cores: 4, max_transcodes: 2, active_seconds: 600, disk_warn_percent: 5,
  disks: [{ free_percent: 40, free_bytes: 4e12, total_bytes: 1e13, holds: ['data'], paths: ['/config'] }, { free_percent: 3, free_bytes: 3e11, total_bytes: 1e13, holds: ['Filme'], paths: ['/media'] }],
  playing: PLAYING,
  users: [{ id: 1, username: 'anna', active: true }, { id: 2, username: 'ben', display_name: 'Ben', active: true, playing: 1, out_bps: 8_000_000 }, { id: 3, username: 'kim', active: false }],
  current: { cpu: 37, cpu_server: 12, mem_used: 4e9, mem_total: 16e9, mem_server: 5e8, out_bps: 1_250_000, out_remote_bps: 1_000_000 },
};
const STATS = { samples: [
  { at: 100, out_bps: 2_000_000, out_remote_bps: 500_000, cpu: 20, cpu_server: 5, mem_used: 4e9, mem_server: 5e8, streams: 1, transcodes: 0 },
  { at: 110, out_bps: 250_000, cpu: 30, streams: 6, transcodes: 2 },
] };
const now = () => Date.now() / 1000;
const HISTORY = { plays: [[now() - 3600, 7, 'movie', 120], [now() - 7200, 33, 'episode', 45]], size: 2, minutes: 165,
  titles: [{ id: 7, title: 'Heat', type: 'movie', plays: 2 }], users: [{ username: 'ben', plays: 2, minutes: 165 }],
  recent: [{ at: now() - 3600, user: 'ben', item: { id: 33, type: 'episode', title: 'Tabula Rasa', grandparentTitle: 'Lost', parentIndex: 1, index: 3 }, minutes: 45 }] };

let w: VueWrapper | null = null;
async function open(more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/dashboard': DASH, 'GET /api/dashboard/stats': STATS, 'GET /api/dashboard/history': HISTORY, 'POST /api/dashboard/stop': {}, ...more });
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
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('the dashboard', () => {
  it('the tiles: playing, converting, bandwidth, processor, memory, users, the fullest disk', async () => {
    const w = await open();
    expect(tile(w, 'Playing now').get('.val').text()).toBe('2');
    expect(tile(w, 'Playing now').get('.note').text()).toBe('1 of them converted (at most 2 at once)');
    expect(tile(w, 'Bandwidth').get('.note').text()).toMatch(/local · .* remote/);
    expect(tile(w, 'Processor').get('.note').text()).toContain('4 cores');
    expect(tile(w, 'Memory').get('.val').text()).toBe('25 %');
    expect(tile(w, 'Active users').get('.val').text()).toBe('2');
    expect(tile(w, 'Active users').get('.note').text()).toBe('of 3 · active = seen in the last 10 min');
    // The fullest disk first, marked below the warning; the other one in the tooltip.
    expect(tile(w, 'Disk space').get('.val').text()).toBe('3.0 %');
    expect(tile(w, 'Disk space').get('.val').classes()).toContain('err');
    expect(tile(w, 'Disk space').get('.note').text()).toContain('Filme · 1 more disks');
    expect(tile(w, 'Disk space').attributes('title')).toContain('data folder');
  });

  it('what plays now: who, how, the picture and the sound as the player sees them', async () => {
    const w = await open();
    const [heat, lost] = w.findAll('.np');
    expect(heat.get('.np-who').text()).toBe('benTranscode 720p');
    expect(heat.get('.np-method').classes()).toContain('warn');
    expect(heat.get('.np-rows').text()).toContain('Remote (1.2.3.4)');
    expect(heat.get('.np-rows').text()).toContain('4K (HEVC Main 10 HDR) → 720p (H.264) — Transcode (hw)');
    expect(heat.get('.np-rows').text()).toContain('German (EAC3 5.1) — Direct');
    expect(heat.get('.pbar i').attributes('style')).toMatch(/width: (9\.99\d*|10)%/);
    expect(lost.get('b').text()).toBe('Lost');
    expect(lost.text()).toContain('S1 E3 · Tabula Rasa');
    expect(lost.get('.np-prog').text()).toContain('⏸ Paused');
    expect(lost.get('.np-method').text()).toBe('Direct play');
  });

  it('a paused one stays where it is; a playing one moves on between updates', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval', 'setTimeout', 'clearTimeout'] });
    const w = await open();
    const at = () => w.findAll('.np').map(n => n.get('.np-prog .dim').text().split(' / ')[0]);
    const before = at();
    await vi.advanceTimersByTimeAsync(5000);
    const after = at();
    expect(after[1]).toBe(before[1]);
    expect(after[0]).not.toBe(before[0]);
  });

  it('stopping playback with a message', async () => {
    const w = await open();
    await w.findAll('.np-stop')[0].trigger('click');
    await w.get('.modal textarea, .modal input').setValue('Bitte Pause');
    await button(w, 'Stop playback').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')?.body).toEqual({ user: 2, item: 7, message: 'Bitte Pause' });
    expect(toastState.text).toBe('Playback stopped');
    expect(w.find('.modal').exists()).toBe(false);
  });

  it('stopping that fails says why, and the dialog stays', async () => {
    const w = await open({ 'POST /api/dashboard/stop': json({ error: 'Not playing any more' }, 404) });
    await w.findAll('.np-stop')[0].trigger('click');
    await button(w, 'Stop playback').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Not playing any more');
    expect(w.find('.modal').exists()).toBe(true);
  });

  it('the charts: bandwidth in the unit of its peak, local and remote apart', async () => {
    await open();
    const bw = lines.find(l => l.series.some(s => s.name === 'Remote'))!;
    expect(bw.fmt(12, true)).toBe('12 Mbit/s');
    expect(bw.series.map(s => s.values)).toEqual([[12, 2], [4, 0]]);
    const streams = lines.find(l => l.series.some(s => s.name === 'Converted'))!;
    expect(streams.max).toBe(6);
    // Memory against the whole memory, in GB.
    const mem = lines.find(l => l.max === 16)!;
    expect(mem.series[0].values).toEqual([4, null]);
  });

  it('the range of the charts is asked for and kept', async () => {
    const w = await open();
    const select = w.findAll('select').find(s => s.findAll('option').some(o => o.text() === 'Last 7 days'))!;
    await select.setValue('7d');
    await flushPromises();
    expect(calls.at(-1)?.path).toBe('/api/dashboard/stats?range=7d');
    expect(localStorage.getItem('vue-dashRange')).toBe('7d');
  });

  it('the history per day, the latest viewings', async () => {
    const w = await open();
    const hist = bars.at(-1)!.buckets;
    expect(hist).toHaveLength(30);
    const total = hist.reduce((a, b) => a + b.parts.movie + b.parts.episode, 0);
    expect(total).toBe(2);
    expect(w.text()).toContain('Lost · S1E3 Tabula Rasa');
  });

  it('the server down', async () => {
    const w = await open({ 'GET /api/dashboard': json({ error: 'Admins only' }, 403) });
    expect(w.get('.err').text()).toBe('Admins only');
  });
});
