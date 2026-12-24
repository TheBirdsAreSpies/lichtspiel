// The server's settings (views/ServerSettingsView.vue, owner): the tabs, the search, saving, numbers, ffmpeg.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import ServerSettingsView from '../src/views/ServerSettingsView.vue';
import { fakeServer, json, type Answer, type Call } from './server';

const SETTINGS = {
  settings: { server_name: 'Kino', port: 8484, public_url: '', invite_default_days: 7, home_profiles: true, smtp_host: '', smtp_port: 587,
    hw_device: '/dev/dri/renderD130', h264_preset: 'veryfast', h264_minimum_crf: 18, max_transcodes: 3, max_gpu_transcodes: 0, credits_from_picture: true, hdr_tone_mapping: false },
  port_in_use: 8484, lan_url: 'http://192.168.1.5:8484', data_dir: '/volume1/lichtspiel', your_address: '192.168.1.20', your_address_trusted: true, you_are_local: true,
  scan_intervals: [], played_thresholds: [90], credits_marker_choices: [], played_at_choices: [], languages: [{ code: 'de-DE', name: 'Deutsch' }], h264_presets: ['veryfast', 'medium'],
};
const TC = { ffmpeg_found: true, ffmpeg_version: '7.1', hardware_encoders: ['h264_vaapi'], hardware_working: ['h264_vaapi'], render_device: true, hw_in_use: 'vaapi',
  devices: [{ value: '/dev/dri/renderD128', name: 'Intel UHD', backend: 'vaapi' }] };

let calls: Call[];
async function open(tab = 'general', more: Record<string, Answer> = {}) {
  calls = fakeServer({ 'GET /api/settings': SETTINGS, 'GET /api/transcoder': TC, 'PUT /api/settings': {}, 'GET /api/status': { name: 'Kino', version: '1', setup_needed: false }, ...more });
  const w = mount(ServerSettingsView, { props: { tab }, global: { plugins: [router], stubs: { teleport: true, MaintenancePanel: true, ApiView: true, PluginHits: true } } });
  await flushPromises();
  return w;
}
const field = (w: VueWrapper, k: string) => w.get<HTMLInputElement>('#s-' + k);
const save = async (w: VueWrapper) => { await w.get('.actions button.primary').trigger('click'); await flushPromises(); };
const put = () => calls.filter(c => c.method === 'PUT').map(c => c.body as Record<string, unknown>);

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'owner', admin: true, prefs: {} } as never;
});
afterEach(() => vi.unstubAllGlobals());

describe('the page', () => {
  it("a tab's rows with their values; where the server sees you", async () => {
    const w = await open();
    expect(field(w, 'server_name').element.value).toBe('Kino');
    expect(field(w, 'port').element.value).toBe('8484');
    expect(w.text()).toContain('/volume1/lichtspiel');
    expect(w.find('#s-h264_preset').exists()).toBe(false);
    const net = await open('network');
    expect(net.text()).toContain('http://192.168.1.5:8484');
    expect(net.text()).toContain('The server sees you as 192.168.1.20 — home network.');
  });
  it('the folders for pictures and .nfo files are behind "Advanced": open when one is set, always found by the search', async () => {
    const w = await open('metadata');
    expect(w.find('#s-nfo_dir').exists()).toBe(false);
    await w.findAll('button').find(b => b.text().startsWith('Advanced'))!.trigger('click');
    expect(w.find('#s-nfo_dir').exists() && w.find('#s-pictures_dir').exists()).toBe(true);
    const set = await open('metadata', { 'GET /api/settings': { ...SETTINGS, settings: { ...SETTINGS.settings, nfo_dir: '/nfo' } } });
    expect(field(set, 'nfo_dir').element.value).toBe('/nfo');
    const found = await open();
    await found.get('.set-search').setValue('Folder for pictures');
    expect(found.find('#s-pictures_dir').exists()).toBe(true);
  });
  it('the transcoder: ffmpeg and the graphics chip, a device the list does not know kept', async () => {
    const w = await open('transcoder');
    expect(w.text()).toContain('ffmpeg found: 7.1');
    expect(w.text()).toContain('Converting with: vaapi');
    const dev = w.get<HTMLSelectElement>('#s-hw_device');
    expect(dev.findAll('option').map(o => o.element.value)).toEqual(['', '/dev/dri/renderD128', '/dev/dri/renderD130']);
    expect(dev.element.value).toBe('/dev/dri/renderD130');
  });
  it('without ffmpeg, what needs it is switched off', async () => {
    const w = await open('transcoder', { 'GET /api/transcoder': { ...TC, ffmpeg_found: false, hardware_encoders: [], devices: [] } });
    expect(w.text()).toContain('ffmpeg was not found.');
    expect(field(w, 'hw_device').element.tagName).toBe('INPUT');
    const w2 = await open('tasks', { 'GET /api/transcoder': { ...TC, ffmpeg_found: false } });
    const box = w2.findAll('label.check').find(l => l.text().includes('credits') && l.find('input').attributes('disabled') !== undefined);
    expect(box).toBeDefined();
  });
  it('the search goes through every tab and leads to the tab', async () => {
    const w = await open();
    await w.get('.set-search').setValue('segment');
    expect(w.findAll('section.panel h2').map(h => h.text())).toEqual(['Transcoder']);
    expect(w.find('#s-hls_segment_seconds').exists()).toBe(true);
    await w.get('.set-search').setValue('xyzzy');
    expect(w.get('.empty').text()).toBe('No setting matches “xyzzy”.');
  });
});

describe('saving', () => {
  it('sends every setting, numbers as numbers, with the time zone', async () => {
    const w = await open();
    await field(w, 'server_name').setValue('Heimkino');
    await field(w, 'invite_default_days').setValue(' 14 ');
    await w.findAll('label.check input')[0].setValue(false);
    await save(w);
    const b = put()[0];
    expect(b).toMatchObject({ server_name: 'Heimkino', port: 8484, invite_default_days: 14, home_profiles: false, max_transcodes: 3, h264_preset: 'veryfast' });
    // (In UTC, as on GitHub's runners, that is -0, which the JSON sends as 0.)
    expect(b.utc_offset_minutes).toBe(-new Date().getTimezoneOffset() || 0);
    expect(toastState.text).toBe('Saved');
  });
  it('music details online: shown with the details, on as the server says, sent when switched off', async () => {
    const w = await open('metadata', { 'GET /api/settings': { ...SETTINGS, settings: { ...SETTINGS.settings, music_details: true } } });
    const row = w.findAll('label.check').find(l => l.text() === 'Music details online')!;
    expect(row.get('input').element.checked).toBe(true);
    expect(row.element.parentElement!.textContent).toContain('MusicBrainz, the Cover Art Archive and Wikipedia');
    await row.get('input').setValue(false);
    await save(w);
    expect(put()[0].music_details).toBe(false);
    setLang('de');
    const de = await open('metadata');
    expect(de.findAll('label.check').some(l => l.text() === 'Musik-Details online')).toBe(true);
    expect(de.text()).toContain('Cover in den Album-Ordnern bleiben.');
  });
  it("what the server says: details downloaded again, a restart needed", async () => {
    const w = await open('general', { 'PUT /api/settings': { refetching: 12, restart_needed: 'The server keeps using port 8484 until it is restarted.' } });
    await save(w);
    expect(toastState.text).toBe('Saved · details for 12 movies and shows are being downloaded again in the new language · The server keeps using port 8484 until it is restarted.');
  });
  it('an emptied number or a typo is named and nothing is sent, not 0 or nothing', async () => {
    const w = await open('transcoder');
    await field(w, 'max_transcodes').setValue('');
    await save(w);
    expect(toastState.text).toBe('Maximum simultaneous video transcodes (0 = no limit): enter a number');
    await field(w, 'max_transcodes').setValue('4');
    await field(w, 'h264_minimum_crf').setValue('2O');
    await save(w);
    expect(toastState.text).toBe('Best allowed x264 quality (minimum CRF): enter a number');
    expect(put()).toEqual([]);
    await field(w, 'h264_minimum_crf').setValue('20');
    await save(w);
    expect(put()[0]).toMatchObject({ max_transcodes: 4, h264_minimum_crf: 20 });
  });
  it('in German', async () => {
    setLang('de');
    const w = await open();
    await field(w, 'port').setValue('');
    await save(w);
    expect(toastState.text).toBe('Port: bitte eine Zahl eingeben');
  });
  it("a refusal: the server's message", async () => {
    const w = await open('general', { 'PUT /api/settings': json({ error: 'port must be 1-65535' }, 400) });
    await field(w, 'port').setValue('0');
    await save(w);
    expect(put()[0].port).toBe(0);
    expect(toastState.text).toBe('port must be 1-65535');
    expect(w.get('.actions button.primary').attributes('disabled')).toBeUndefined();
  });
  it('the test mail: the mail settings saved first, then sent to the address asked for', async () => {
    const w = await open('general', { 'POST /api/settings/mail-test': { to: 'me@example.com' } });
    await field(w, 'smtp_host').setValue('smtp.example.com');
    await w.findAll('button').find(b => b.text() === 'Save and send a test mail')!.trigger('click');
    await w.get('.modal input').setValue('me@example.com');
    await w.findAll('.modal button').find(b => b.text() === 'Send')!.trigger('click');
    await flushPromises();
    expect(put()[0]).toMatchObject({ smtp_host: 'smtp.example.com', smtp_port: 587 });
    expect(calls.find(c => c.path === '/api/settings/mail-test')?.body).toEqual({ to: 'me@example.com', lang: 'en' });
    expect(toastState.text).toBe('Test mail sent to me@example.com');
  });
});
