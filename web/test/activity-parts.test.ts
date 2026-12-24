// The background work panel (ActivityPanel), who watched a title (ActivityRow), watching together (TogetherDialog,
// TogetherPeople) and the queue at the top (QueueChip).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { upQueue } from '../src/queue';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import ActivityPanel from '../src/components/ActivityPanel.vue';
import ActivityRow from '../src/components/ActivityRow.vue';
import QueueChip from '../src/components/QueueChip.vue';
import TogetherDialog from '../src/components/TogetherDialog.vue';
import TogetherPeople from '../src/components/TogetherPeople.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const global = { plugins: [router], stubs: { teleport: true, Icon: true, TogetherPeople: true } };
function mountIt(c: object, props: Record<string, unknown>, routes: Record<string, Answer> = {}) {
  calls = fakeServer(routes);
  w = mount(c as never, { props: props as never, global, attachTo: document.body });
  return w;
}
const button = (w: VueWrapper, text: string) => w.findAll('button').filter(b => b.text() === text).at(-1)!;
const ACT = { job: { label: 'Detecting credits', done: 3, total: 10, step: 3, steps: 10, items: ['Heat'], more: 6 }, scanning: ['Filme'],
  details: { working: ['Ronin'], total: 12, queued: ['A', 'B'], more: 10 }, next: { credits: { n: 0, examples: [] }, intros: { n: 4, mode: 'scheduled', examples: ['Lost'] }, held: 'job' }, last: { message: 'Scan done', ok: true } };

beforeEach(async () => { setLang('en'); session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never; upQueue.list = []; await router.push('/'); });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML = ''; });

describe('the background work panel', () => {
  it('what runs, scans, details, what is planned and why it waits; read again every 3 s', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const w = mountIt(ActivityPanel, {}, { 'GET /api/activity': ACT });
    await flushPromises();
    expect(w.text()).toContain('Detecting credits: 3 of 10');
    expect(w.text()).toContain('… and 6 more');
    expect(w.text()).toContain('Waiting (12)');
    expect(w.text()).toContain('Waits until the running job is done.');
    await vi.advanceTimersByTimeAsync(3000);
    expect(calls.filter(c => c.path === '/api/activity')).toHaveLength(2);
  });

  it('closed: no more reading, also when an answer comes after', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let release: () => void = () => {};
    const w = mountIt(ActivityPanel, {}, { 'GET /api/activity': () => new Promise(r => { release = () => r(ACT); }) });
    w.unmount();
    release();
    await flushPromises();
    await vi.advanceTimersByTimeAsync(30000);
    expect(calls.filter(c => c.path === '/api/activity')).toHaveLength(1);
  });

  it('a click outside closes it', async () => {
    const w = mountIt(ActivityPanel, {}, { 'GET /api/activity': ACT });
    await flushPromises();
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(w.emitted('close')).toHaveLength(1);
  });
});

describe('who watched a title', () => {
  it('the initials and a line; the list of it all, by kind', async () => {
    const w = mountIt(ActivityRow, { id: 7 }, { 'GET /api/items/7/activity': { people: [{ id: 1, name: 'anna', me: true }, { id: 2, name: 'Ben', me: false }, { id: 3, name: 'eva', me: false }], entries: [
      { user: 2, kind: 'watching', at: 0, progress: 40, item: { id: 32, type: 'episode', title: 'Pilot', index: 1, parentIndex: 1 } },
      { user: 1, kind: 'rated', at: 0, rating: 8, item: null },
      { user: 3, kind: 'watchlist', at: 0, item: null },
    ] } });
    await flushPromises();
    expect(w.findAll('.act-row .act-face').map(f => f.text())).toEqual(['A', 'B', 'E']);
    expect(w.get('.act-row').text()).toContain('Activity from you and Ben and eva');
    await w.get('.act-row').trigger('click');
    const entries = w.findAll('.act-entry');
    expect(entries[0].text()).toContain('Ben is watching it (40 %)');
    expect(entries[0].text()).toContain('S1 E1 · Pilot');
    expect(entries[1].get('.act-stars').text()).toBe('★★★★★');
    expect(entries[1].text()).toContain('You rated it');
    expect(entries[2].text()).toContain('eva put it on their watchlist');
  });

  it('nothing: no row', async () => {
    const w = mountIt(ActivityRow, { id: 7 }, { 'GET /api/items/7/activity': { people: [], entries: [] } });
    await flushPromises();
    expect(w.find('.act-row').exists()).toBe(false);
  });
});

describe('watching together', () => {
  it('a room for the first episode not watched, from where it stopped; its link; started', async () => {
    const w = mountIt(TogetherDialog, { item: { id: 30, type: 'show', title: 'Lost' } as Item }, {
      'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [{ id: 31, viewCount: 1 }, { id: 32, viewOffset: 90_000 }] } },
      'POST /api/together': { code: 'ROOM1' },
    });
    await flushPromises();
    expect(calls.find(c => c.method === 'POST')?.body).toEqual({ item: 32, position: 90_000 });
    expect((w.get('input').element as HTMLInputElement).value).toMatch(/#\/together\/ROOM1$/);
    await button(w, '▶ Start watching').trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/together/ROOM1'));
  });

  it('a room that cannot be opened says why', async () => {
    const w = mountIt(TogetherDialog, { item: { id: 7, type: 'movie', title: 'Heat' } as Item }, { 'POST /api/together': json({ error: 'Not allowed' }, 403) });
    await flushPromises();
    expect(w.get('.err').text()).toBe('Not allowed');
    expect(button(w, '▶ Start watching').attributes('disabled')).toBeDefined();
  });

  it('the people who may see it, not those in the room; the ticked ones asked in', async () => {
    const w = mountIt(TogetherPeople, { code: 'ROOM1' }, {
      'GET /api/together/ROOM1/people': { people: [{ id: 2, name: 'Ben', online: true }, { id: 3, name: 'eva' }, { id: 1, name: 'anna', in_room: true }] },
      'POST /api/together/ROOM1/invite': {},
    });
    await flushPromises();
    expect(w.findAll('label').map(l => l.text())).toEqual(['Ben  · online', 'eva']);
    await button(w, 'Invite the ticked').trigger('click');
    expect(toastState.text).toBe('Tick who you want to watch with');
    await w.findAll('input')[0].setValue(true);
    await button(w, 'Invite the ticked').trigger('click');
    await flushPromises();
    expect(calls.at(-1)?.body).toEqual({ users: [2] });
    expect(toastState.text).toBe('Invited: Ben');
    expect(w.findAll('input')[0].attributes('disabled')).toBeDefined();
  });
});

describe('the queue at the top', () => {
  it('how many; moved up, taken off, played from the first', async () => {
    upQueue.list = [{ id: 1, type: 'movie', title: 'A' }, { id: 2, type: 'movie', title: 'B' }, { id: 3, type: 'movie', title: 'C' }] as Item[];
    const w = mountIt(QueueChip, {});
    expect(w.get('.qchip').text()).toBe('Queue (3)');
    await w.get('.qchip').trigger('click');
    expect(w.findAll('.qlist .li')[0].find('[aria-label="Move up"]').exists()).toBe(false);
    await w.findAll('.qlist [aria-label="Move up"]')[1].trigger('click');
    expect(upQueue.list.map(x => x.title)).toEqual(['A', 'C', 'B']);
    await w.findAll('.qlist [aria-label="Remove"]')[0].trigger('click');
    expect(upQueue.list.map(x => x.title)).toEqual(['C', 'B']);
    await button(w, '▶ Play the queue').trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('3'));
    expect(upQueue.list.map(x => x.title)).toEqual(['B']);
  });

  it('cleared: no chip', async () => {
    upQueue.list = [{ id: 1, type: 'movie', title: 'A' }] as Item[];
    const w = mountIt(QueueChip, {});
    await w.get('.qchip').trigger('click');
    await button(w, 'Clear the queue').trigger('click');
    expect(w.find('.qchip').exists()).toBe(false);
  });
});
