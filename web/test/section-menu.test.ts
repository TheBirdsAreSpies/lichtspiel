// The "⋯" beside a library in the left menu (components/SectionMenu.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { activity } from '../src/activity';
import { session, type Section } from '../src/api';
import { setLang } from '../src/i18n';
import { navList } from '../src/nav';
import { router } from '../src/router';
import { toastState } from '../src/toast';
import SectionMenu from '../src/components/SectionMenu.vue';
import { fakeServer, json, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const SHOWS = { id: 2, key: '2', title: 'Serien', type: 'show' } as Section;
async function open(routes: Record<string, Answer> = {}, section: Section = SHOWS) {
  calls = fakeServer({ 'GET /library/sections': { MediaContainer: { Directory: [SHOWS] } }, 'GET /api/metadata/status': {}, 'POST /api/me/prefs': {}, 'PUT /api/me/sidebar': {}, ...routes });
  w = mount(SectionMenu, { props: { section }, global: { plugins: [router], stubs: { teleport: true, Icon: true, AccessDialog: true } }, attachTo: document.body });
  await w.get('.nav-more').trigger('click');
  await flushPromises();
  return w;
}
const rows = (w: VueWrapper) => w.findAll('.menu-row').map(b => b.text());
const row = (w: VueWrapper, text: string) => w.findAll('.menu-row').find(b => b.text() === text)!;

beforeEach(() => {
  setLang('en');
  session.me = { id: 1, username: 'anna', admin: true, prefs: {} } as never;
  session.sections = [SHOWS, { id: 1, key: '1', title: 'Filme', type: 'movie' }];
});
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML = ''; });

describe("a library's menu", () => {
  it("the owner's tools (intros only for shows) and pinning; someone else only pinning", async () => {
    let w = await open();
    expect(rows(w)).toEqual(['Scan library files', 'Refresh all metadata', 'Analyze', 'Deep analysis', 'Detect credits again (all videos)', 'Detect intros again (all seasons)', 'Empty trash', 'Grant access…', 'Manage library', 'Unpin']);
    w.unmount();
    w = await open({}, { id: 1, key: '1', title: 'Filme', type: 'movie' } as Section);
    expect(rows(w)).not.toContain('Detect intros again (all seasons)');
    w.unmount();
    session.me = { id: 2, username: 'ben', admin: false, prefs: {} } as never;
    w = await open();
    expect(rows(w)).toEqual(['Unpin']);
  });

  it('a scan: said, and the counts asked for again a moment later', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout'] });
    const w = await open({ 'POST /library/sections/2/refresh': {} });
    await row(w, 'Scan library files').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Scanning Serien');
    expect(w.find('.menu').exists()).toBe(false);
    await vi.advanceTimersByTimeAsync(800);
    expect(calls.some(c => c.path === '/library/sections')).toBe(true);
  });

  it('intros again over every season only after asking', async () => {
    const w = await open({ 'POST /library/sections/2/intros': { episodes: 240 } });
    await row(w, 'Detect intros again (all seasons)').trigger('click');
    expect(w.get('.modal').text()).toContain('Listen to every season of “Serien” again');
    expect(calls.some(c => c.method === 'POST' && c.path.includes('intros'))).toBe(false);
    await w.findAll('button').find(b => b.text() === 'Start')!.trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path.includes('intros'))?.path).toBe('/library/sections/2/intros?all=1');
    expect(toastState.text).toBe('Listening to 240 episodes for intros — progress is shown at the top');
  });

  it('the trash: its count asked for fresh, emptied only after asking; an empty one is just said', async () => {
    let w = await open({ 'GET /library/sections/2': { id: 2, title: 'Serien', trash: 3 }, 'POST /library/sections/2/emptyTrash': { removed: 3 } });
    await row(w, 'Empty trash').trigger('click');
    await flushPromises();
    const before = activity.finished;
    expect(w.get('.modal').text()).toContain('Take 3 unavailable items out of “Serien” for good?');
    expect(calls.some(c => c.path.includes('emptyTrash'))).toBe(false);
    await w.get('.modal button.danger').trigger('click');
    await flushPromises();
    expect(calls.find(c => c.path.includes('emptyTrash'))?.method).toBe('POST');
    expect(toastState.text).toBe('3 items taken out');
    expect(activity.finished, 'the open page reads itself again').toBe(before + 1);
    w.unmount();
    w = await open({ 'GET /library/sections/2': { id: 2, title: 'Serien', trash: 0 } });
    await row(w, 'Empty trash').trigger('click');
    await flushPromises();
    expect(w.find('.modal').exists()).toBe(false);
    expect(toastState.text).toBe('The trash of “Serien” is empty');
  });

  it('unpinned from the menu', async () => {
    const w = await open();
    await row(w, 'Unpin').trigger('click');
    await flushPromises();
    expect(navList.value.find(e => e.key === 's2')?.hidden).toBe(true);
    expect(calls.find(c => c.path === '/api/me/sidebar')?.body).toMatchObject({ hidden: ['s2'] });
    expect(toastState.text).toBe('Unpinned — it is under “More” in the menu');
  });

  it('a refusal is said; a click outside closes it', async () => {
    const w = await open({ 'POST /library/sections/2/analyze': json({ error: 'Busy' }, 409) });
    await row(w, 'Analyze').trigger('click');
    await flushPromises();
    expect(toastState.text).toBe('Busy');
    await w.get('.nav-more').trigger('click');
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    await flushPromises();
    expect(w.find('.menu').exists()).toBe(false);
  });
});
