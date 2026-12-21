// Kids mode: the menu has the libraries (and the channels) only, and the grown-ups' pages lead home.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '../src/api';
import { setLang } from '../src/i18n';
import { navList } from '../src/nav';
import { router } from '../src/router';
import { fakeServer } from './server';

beforeEach(() => {
  setLang('en');
  fakeServer({});
  session.sections = [{ id: 1, key: '1', title: 'Filme', type: 'movie' }, { id: 2, key: '2', title: 'Serien', type: 'show' }];
});
afterEach(() => { vi.unstubAllGlobals(); session.me = null; });

describe('kids mode', () => {
  it('the menu has the libraries and the channels only', () => {
    session.me = { id: 2, username: 'kid', admin: false, kids: true, channels: true, movie_night: true, prefs: {} } as never;
    expect(navList.value.map(e => e.key)).toEqual(['s1', 's2', 'channels']);
    session.me = { id: 2, username: 'kid', admin: false, kids: false, channels: true, prefs: {} } as never;
    expect(navList.value.map(e => e.key)).toContain('playlists');
  });
  it('settings, downloads and statistics lead home', async () => {
    session.me = { id: 2, username: 'kid', admin: false, kids: true, prefs: {} } as never;
    for (const to of ['/settings', '/downloads', '/stats', '/playlists']) {
      await router.push(to);
      expect(router.currentRoute.value.name, to).toBe('home');
    }
    await router.push('/watchlist');
    expect(router.currentRoute.value.name).toBe('watchlist');
  });
});
