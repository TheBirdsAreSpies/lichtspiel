// Small boxes: "Something short" (ShortDialog), Download (DownloadDialog), Report a problem (ReportDialog).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item, type Section } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import DownloadDialog from '../src/components/DownloadDialog.vue';
import ReportDialog from '../src/components/ReportDialog.vue';
import ShortDialog from '../src/components/ShortDialog.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { plugins: [router], stubs: { teleport: true, PosterCard: { props: ['item'], template: '<a class="pc" href="#">{{ item.title }}</a>' } } };
function open(c: object, props: Record<string, unknown>, routes: Record<string, Answer>) {
  calls = fakeServer({ 'POST /api/me/prefs': {}, ...routes });
  w = mount(c as never, { props: props as never, global });
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const asked = () => calls.filter(c => c.method === 'GET').map(c => decodeURIComponent(c.path));
const md = (items: unknown[]) => ({ MediaContainer: { Metadata: items } });

beforeEach(() => { setLang('en'); localStorage.clear(); session.me = { id: 1, username: 'anna', admin: false, can_download: true, prefs: {} } as never; });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('something short', () => {
  it('from home: what fits into the time kept last; what is begun with the time left', async () => {
    localStorage.setItem('shortMinutes', '45');
    const w = open(ShortDialog, {}, { 'GET /api/short': md([{ id: 7, title: 'Heat', duration: 2_400_000, viewOffset: 600_000 }, { id: 8, title: 'Short', duration: 1_200_000 }]) });
    await flushPromises();
    expect(asked()).toEqual(['/api/short?minutes=45']);
    expect(w.get('button.primary').text()).toBe('45 min');
    expect(w.findAll('.picklist .dim').map(d => d.text())).toEqual(['30 min left', '20 min']);
  });

  it('a time of its own (at most 10 hours), kept for next time; nothing fits', async () => {
    const w = open(ShortDialog, {}, { 'GET /api/short': md([]) });
    await flushPromises();
    await w.get('input[type=number]').setValue('900');
    await w.get('input[type=number]').trigger('change');
    await flushPromises();
    expect(asked().at(-1)).toBe('/api/short?minutes=600');
    expect(localStorage.getItem('shortMinutes')).toBe('600');
    expect(w.text()).toContain('Nothing you are watching or have on your watchlist fits into 600 minutes.');
  });

  it('from a show library: its episodes not watched, in random order; from a playlist: its titles', async () => {
    let w = open(ShortDialog, { section: { id: 2, key: '2', title: 'Serien', type: 'show' } as Section }, { 'GET /library/sections/2/all': md([]) });
    await flushPromises();
    expect(asked()).toEqual(['/library/sections/2/all?sort=random:asc&start=0&size=30&duration>=1&duration<=30&type=episode&unwatched=true']);
    expect(w.text()).toContain('Nothing in “Serien” that you have not watched fits into 30 minutes.');
    w.unmount();
    w = open(ShortDialog, { playlist: { id: 5, title: 'Abends' } }, { 'GET /playlists/5/items': md([]) });
    await flushPromises();
    expect(asked()).toEqual(['/playlists/5/items?sort=random&start=0&size=30&duration>=1&duration<=30&watched=false']);
  });

  it('an older answer that comes last is not shown', async () => {
    let slow: (v: unknown) => void = () => {};
    const w = open(ShortDialog, {}, { 'GET /api/short?minutes=30': () => new Promise(r => { slow = r; }), 'GET /api/short?minutes=20': md([{ id: 1, title: 'Fits' }]) });
    await w.findAll('.picktimes button')[0].trigger('click');
    await flushPromises();
    slow(md([{ id: 2, title: 'Old' }]));
    await flushPromises();
    expect(w.findAll('.pc').map(a => a.text())).toEqual(['Fits']);
  });

  it('a title opened closes the box', async () => {
    const w = open(ShortDialog, {}, { 'GET /api/short': md([{ id: 8, title: 'Short', duration: 1_200_000 }]) });
    await flushPromises();
    await w.get('.pc').trigger('click');
    expect(w.emitted('close')).toHaveLength(1);
  });
});

describe('download', () => {
  const HEAT = { id: 7, type: 'movie', title: 'Heat', duration: 3_600_000, Media: [{ size: 1e9 }] } as Item;

  it('the qualities with their sizes, never more than the original; the last one chosen', async () => {
    session.me = { ...session.me!, prefs: { dlQuality: '720p-4' } } as never;
    const w = open(DownloadDialog, { item: HEAT }, {});
    const opts = w.findAll('#dl-q option').map(o => o.text());
    expect(opts[0]).toBe('Original quality · 1,000 MB');
    expect(opts[1]).toBe('1080p 8 Mbps · ≈ 1,000 MB');  // (would be 3.7 GB: the original is smaller)
    expect(opts[4]).toBe('720p 2 Mbps · ≈ 972 MB');  // (2 Mbit/s picture and 160 kbit/s sound for an hour)
    expect((w.get('#dl-q').element as HTMLSelectElement).value).toBe('720p-4');
  });

  it('someone who may not convert gets the original only', async () => {
    session.me = { ...session.me!, allow_transcode: false, prefs: { dlQuality: '720p-4' } } as never;
    const w = open(DownloadDialog, { item: HEAT }, {});
    expect((w.get('#dl-q').element as HTMLSelectElement).value).toBe('original');
    expect(w.findAll('#dl-q option').filter(o => o.attributes('disabled') !== undefined)).toHaveLength(6);
    expect(w.text()).toContain('You may not have videos converted');
  });

  it('a show: what was done said in parts', async () => {
    const w = open(DownloadDialog, { item: { id: 30, type: 'show', title: 'Lost', leafCount: 5 } as Item }, {
      'POST /api/downloads': { added: 4, ready: 0, queued: 3, already: 1, refused: 1 }, 'GET /api/downloads': { downloads: [], queued: 3, converting: 0 },
    });
    expect(w.text()).toContain('5 videos');
    await w.get('#dl-q').setValue('720p-2');
    await button(w, 'Download').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path === '/api/downloads' && c.method === 'POST')?.body).toEqual({ ids: [30], quality: '720p-2' });
    expect(calls.find(c => c.path === '/api/me/prefs')?.body).toEqual({ dlQuality: '720p-2' });
    expect(toastState.text).toBe('Downloads: 3 being converted, 1 already there, 1 left out (you may not convert)');
    expect(w.emitted('close')).toHaveLength(1);
  });

  it('a refusal keeps the box', async () => {
    const w = open(DownloadDialog, { item: HEAT }, { 'POST /api/downloads': json({ error: 'Downloads are off' }, 403) });
    await button(w, 'Download').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Downloads are off');
    expect(w.emitted('close')).toBeUndefined();
    expect(button(w, 'Download').attributes('disabled')).toBeUndefined();
  });
});

describe('report a problem', () => {
  it('the kind and what happens, thanked; a refusal', async () => {
    let w = open(ReportDialog, { item: { id: 7, title: 'Heat' } as Item }, { 'POST /library/metadata/7/report': {} });
    await w.get('#rp-kind').setValue('audio');
    await w.get('#rp-note').setValue('No sound after 10 minutes');
    await button(w, 'Send').trigger('click');
    await flushPromises();
    expect(calls[0].body).toEqual({ kind: 'audio', note: 'No sound after 10 minutes' });
    expect(toastState.text).toBe('Thanks — the problem was reported');
    expect(w.emitted('close')).toHaveLength(1);
    w.unmount();
    w = open(ReportDialog, { item: { id: 7, title: 'Heat' } as Item }, { 'POST /library/metadata/7/report': json({ error: 'Too many reports' }, 429) });
    await button(w, 'Send').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Too many reports');
    expect(w.emitted('close')).toBeUndefined();
  });
});
