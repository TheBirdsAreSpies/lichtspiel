// The frame around every page (src/App.vue): the search in the top bar, the left menu (folded, on a phone over the
// page, the owner's part), the person's menu (language, look, signing out, the classic app), the player kept by
// its address, the theme music button and an invitation to watch together.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { lang, setLang } from '../src/i18n';
import { router } from '../src/router';
import { playing } from '../src/pip';
import { theme } from '../src/theme';
import { invites } from '../src/together';
import App from '../src/App.vue';
import { fakeServer, settle, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
const stubs = { RouterView: true, SideList: true, QueueChip: true, ActivityPanel: true, CommandPalette: true, PlayerView: true, PlayOnDialog: true, Icon: true, teleport: true };
const ROUTES = {
  'GET /api/plugins/panels': { panels: [] }, 'GET /api/downloads': { queued: 1, converting: 1 },
  'GET /api/metadata/status': {}, 'POST /api/me/prefs': {}, 'POST /api/logout': {}, 'DELETE /api/together/ab12/invite': {},
};
async function mountApp(me: Record<string, unknown> | null = {}, path = '/stats') {
  calls = fakeServer(ROUTES);
  session.me = me && { id: 1, username: 'anna', admin: false, prefs: {}, ...me } as never;
  await router.push(path);
  w = mount(App, { global: { plugins: [router], stubs }, attachTo: document.body });
  await flushPromises();
  return w;
}
const phone = (yes: boolean) => vi.stubGlobal('matchMedia', (q: string) => ({ matches: yes && q.includes('max-width') }));

beforeEach(() => { setLang('en'); localStorage.clear(); phone(false); session.status = { name: 'Kino', version: '1.2', build: 'abc' } as never; });
afterEach(() => {
  w?.unmount(); w = null; document.body.innerHTML = '';
  vi.useRealTimers(); vi.unstubAllGlobals(); vi.restoreAllMocks();
  playing.id = ''; playing.small = false; theme.playing = false; invites.shown = null; session.me = null;
});

describe('the frame', () => {
  it('signed out: only the page; the tab named after the server', async () => {
    const w = await mountApp(null, '/login');
    expect(w.find('.frame').exists()).toBe(false);
    expect(document.title).toBe('Kino · Lichtspiel');
  });

  it('the owner gets the server part and the dashboard button; downloads only for who may; the version with its source', async () => {
    let w = await mountApp({ can_download: true });
    const links = () => w.findAll('nav.side a').map(a => a.attributes('href'));
    expect(links()).toContain('#/downloads');
    expect(links()).not.toContain('#/users');
    expect(w.find('.npbtn').exists()).toBe(false);
    expect(w.get('.nav-count').text()).toBe('2');
    expect(w.get('.ver').text()).toContain('Lichtspiel 1.2 · abc');
    expect(w.get('.ver a').attributes('href')).toContain('github.com');
    w.unmount();
    w = await mountApp({ admin: true });
    expect(links()).toEqual(expect.arrayContaining(['#/dashboard', '#/server', '#/libraries', '#/users', '#/reports', '#/plugins']));
    expect(links()).not.toContain('#/downloads');
    expect(w.find('.npbtn').exists()).toBe(true);
  });

  it('the search: after a short pause, Enter at once; the box shows what the search page has, and empties elsewhere', async () => {
    const w = await mountApp();
    vi.useFakeTimers();
    const box = w.get('.search input');
    await box.setValue('hea');
    await box.setValue('heat');
    vi.advanceTimersByTime(300);
    expect(router.currentRoute.value.name).toBe('stats');
    vi.advanceTimersByTime(100);
    vi.useRealTimers();
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/search?q=heat'));
    await box.setValue('  ronin ');
    await w.get('.search').trigger('submit');
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/search?q=ronin'));
    // Emptied (its ×): back on the page it was typed on, past everything typed meanwhile.
    vi.useFakeTimers();
    await box.setValue('');
    vi.advanceTimersByTime(400);
    vi.useRealTimers();
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('stats'));
    // Opened from an address: home.
    await router.replace('/search?q=alien');
    window.history.replaceState({ ...window.history.state, back: null }, '');
    await flushPromises();
    await box.setValue('');
    await w.get('.search').trigger('submit');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/'));
    await router.push('/search?q=alien');
    await flushPromises();
    expect((box.element as HTMLInputElement).value).toBe('alien');
    await router.push('/stats');
    await flushPromises();
    expect((box.element as HTMLInputElement).value).toBe('');
    await box.setValue('   ');
    await w.get('.search').trigger('submit');
    expect(router.currentRoute.value.name).toBe('stats');
  });

  it('☰ folds the menu to its icons (kept in this browser); on a phone it opens over the page, and another page closes it', async () => {
    let w = await mountApp();
    await w.get('.burger').trigger('click');
    expect(w.get('.frame').classes()).toContain('nav-small');
    expect(localStorage.getItem('vue-navSmall')).toBe('1');
    w.unmount();
    w = await mountApp();
    expect(w.get('.frame').classes()).toContain('nav-small');
    phone(true);
    await w.get('.burger').trigger('click');
    expect(w.get('.frame').classes()).toEqual(expect.arrayContaining(['side-open', 'nav-small']));
    await w.get('.scrim').trigger('click');
    expect(w.get('.frame').classes()).not.toContain('side-open');
    await w.get('.tabbar button').trigger('click');
    expect(w.get('.frame').classes()).toContain('side-open');
    await router.push('/watchlist');
    await flushPromises();
    expect(w.get('.frame').classes()).not.toContain('side-open');
  });
});

describe("the person's menu", () => {
  const open = async (w: VueWrapper) => { await w.get('.userbtn').trigger('click'); return w.get('.menu'); };

  it('the name and its letter; the language and the look kept with the account', async () => {
    const w = await mountApp({ display_name: 'Anna B.' });
    expect(w.get('.userbtn').text()).toBe('AAnna B.');
    const menu = await open(w);
    const [language, look, accent] = menu.findAll('select');
    await language.setValue('de');
    expect(lang.value).toBe('de');
    await look.setValue('oled');
    await accent.setValue('green');
    await flushPromises();
    expect(calls.filter(c => c.path === '/api/me/prefs').map(c => c.body)).toEqual([{ lang: 'de' }, { theme: 'oled' }, { accent: 'green' }]);
    expect(document.documentElement.dataset.theme).toBe('oled');
    delete document.documentElement.dataset.theme; delete document.documentElement.dataset.accent;
  });

  it('signing out asks first; switching user goes straight to the sign-in; a click on the page closes the menu', async () => {
    const w = await mountApp();
    let menu = await open(w);
    await w.get('main').trigger('click');
    expect(w.find('.menu').exists()).toBe(false);
    menu = await open(w);
    await menu.findAll('button').find(b => b.text() === 'Sign out')!.trigger('click');
    expect(calls.some(c => c.path === '/api/logout')).toBe(false);
    const box = w.get('.modal');
    await box.findAll('button').find(b => b.text() === 'Cancel')!.trigger('click');
    expect(w.find('.modal').exists()).toBe(false);
    menu = await open(w);
    await menu.findAll('button').find(b => b.text() === 'Switch user')!.trigger('click');
    await settle();
    expect(calls.some(c => c.path === '/api/logout')).toBe(true);
    expect(router.currentRoute.value.name).toBe('login');
  });

  it('the classic web app: chosen for this browser, at the same page', async () => {
    const w = await mountApp();
    const href = vi.fn();
    vi.spyOn(window, 'location', 'get').mockReturnValue({ hash: '#/stats', set href(v: string) { href(v); } } as never);
    const menu = await open(w);
    await menu.get('a[href="/"]').trigger('click');
    expect(localStorage.getItem('webApp')).toBe('classic');
    expect(href).toHaveBeenCalledWith('/classic/#/stats');
  });
});

describe('around the pages', () => {
  it('the player follows /play/:id; left, it ends, unless it plays on in picture in picture; back to it as it was', async () => {
    await mountApp({}, '/play/7?t=90');
    expect(playing).toMatchObject({ id: '7', query: { t: '90' }, small: false });
    await router.push('/stats');
    await flushPromises();
    expect(playing.id).toBe('');
    await router.push('/play/7?t=90');
    Object.defineProperty(document, 'pictureInPictureElement', { value: document.createElement('video'), configurable: true });
    await router.push('/stats');
    await flushPromises();
    expect(playing).toMatchObject({ id: '7', small: true });
    await router.push('/play/7?t=5');
    await flushPromises();
    expect(playing).toMatchObject({ id: '7', query: { t: '90' }, small: false });
    delete (document as unknown as Record<string, unknown>).pictureInPictureElement;
  });

  it('the theme music button while it plays: mutes and unmutes', async () => {
    const w = await mountApp();
    expect(w.find('.themebtn').exists()).toBe(false);
    theme.playing = true; theme.muted = false;
    await flushPromises();
    await w.get('.themebtn').trigger('click');
    expect(theme.muted).toBe(true);
    expect(w.get('.themebtn').attributes('title')).toBe('Theme music on');
    await w.get('.themebtn').trigger('click');
    expect(theme.muted).toBe(false);
  });

  it('an invitation: who asks, who is there too; join goes to the room, "No, thanks" tells the server', async () => {
    const w = await mountApp();
    const inv = { code: 'ab12', by: 'Ben', title: 'Heat', members: ['Ben', 'Cleo'] };
    invites.shown = inv;
    await flushPromises();
    expect(w.get('.modal').text()).toContain('Ben asks you to watch “Heat” together.');
    expect(w.get('.modal').text()).toContain('Also there: Cleo');
    await w.get('.modal button.primary').trigger('click');
    await settle();
    expect(router.currentRoute.value.fullPath).toBe('/together/ab12');
    expect(invites.shown).toBeNull();
    invites.shown = inv;
    await flushPromises();
    await w.findAll('.modal button').find(b => b.text() === 'No, thanks')!.trigger('click');
    await settle();
    expect(invites.shown).toBeNull();
    expect(calls.some(c => c.method === 'DELETE' && c.path === '/api/together/ab12/invite')).toBe(true);
  });
});
