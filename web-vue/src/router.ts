// The pages. Hash addresses (/#/item/12), so the server only has to serve / itself.
import { createRouter, createWebHashHistory } from 'vue-router';
import { pref, session } from './api';
import { scrollBehavior } from './scroll';

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: () => import('./views/HomeView.vue') },
    { path: '/login', name: 'login', component: () => import('./views/LoginView.vue'), meta: { open: true } },
    { path: '/login/code', name: 'code', component: () => import('./views/AuthView.vue'), meta: { open: true, signedOut: true } },
    { path: '/forgot', name: 'forgot', component: () => import('./views/AuthView.vue'), meta: { open: true, signedOut: true } },
    { path: '/reset/:code', name: 'reset', component: () => import('./views/AuthView.vue'), meta: { open: true } },
    { path: '/invite/:code', name: 'invite', component: () => import('./views/AuthView.vue'), meta: { open: true, signedOut: true } },
    { path: '/together/:code', name: 'together', component: () => import('./views/TogetherView.vue'), props: true },
    { path: '/downloads', name: 'downloads', component: () => import('./views/DownloadsView.vue') },
    { path: '/server/:tab?', name: 'server', component: () => import('./views/ServerSettingsView.vue'), props: true, meta: { admin: true } },
    { path: '/channels', name: 'channels', component: () => import('./views/ChannelsView.vue') },
    // Movie night: starting one needs a sign-in; taking part (the link with its code) does not.
    { path: '/night', name: 'night', component: () => import('./views/NightView.vue') },
    { path: '/night/:code', name: 'night-code', component: () => import('./views/NightView.vue'), props: true, meta: { open: true } },
    // A guest link: one title without an account.
    { path: '/watch/:code', name: 'watch', component: () => import('./views/WatchView.vue'), props: true, meta: { open: true } },
    // The same player for a guest in a "Watch together" room.
    { path: '/join/:code', name: 'join', component: () => import('./views/WatchView.vue'), props: r => ({ code: String(r.params.code), room: true }), meta: { open: true } },
    { path: '/duplicates', name: 'duplicates', component: () => import('./views/DuplicatesView.vue'), meta: { admin: true } },
    { path: '/reports', name: 'reports', component: () => import('./views/ReportsView.vue'), meta: { admin: true } },
    { path: '/dashboard', name: 'dashboard', component: () => import('./views/DashboardView.vue'), meta: { admin: true } },
    { path: '/libraries', name: 'libraries', component: () => import('./views/LibrariesView.vue'), meta: { admin: true } },
    { path: '/users', name: 'users', component: () => import('./views/UsersView.vue'), meta: { admin: true } },
    { path: '/plugins', name: 'plugins', component: () => import('./views/PluginsView.vue'), meta: { admin: true } },
    // The classic web app's addresses (until 2026-12), in bookmarks and in messages sent then.
    { path: '/section/:id', redirect: to => ({ path: '/library/' + to.params.id }) },
    { path: '/search/:q', redirect: to => ({ path: '/search', query: { q: String(to.params.q) } }) },
    { path: '/api', redirect: '/server/api' },
    { path: '/server/extras', redirect: '/server/metadata' },
    { path: '/stats', name: 'stats', component: () => import('./views/StatsView.vue') },
    { path: '/calendar', name: 'calendar', component: () => import('./views/CalendarView.vue') },
    { path: '/plugin/:id', name: 'plugin', component: () => import('./views/PluginPageView.vue'), props: true },
    { path: '/link/:code?', name: 'link', component: () => import('./views/LinkView.vue'), props: true },
    { path: '/library/:id', name: 'library', component: () => import('./views/LibraryView.vue'), props: true },
    { path: '/item/:id', name: 'item', component: () => import('./views/ItemView.vue'), props: true },
    { path: '/search', name: 'search', component: () => import('./views/SearchView.vue') },
    { path: '/person/:id', name: 'person', component: () => import('./views/PersonView.vue'), props: true },
    { path: '/settings/:tab?', name: 'settings', component: () => import('./views/SettingsView.vue'), props: true },
    { path: '/watchlist', name: 'watchlist', component: () => import('./views/WatchlistView.vue') },
    { path: '/playlists', name: 'playlists', component: () => import('./views/PlaylistsView.vue') },
    { path: '/playlist/:id', name: 'playlist', component: () => import('./views/PlaylistView.vue'), props: true },
    // The player itself is shown by App.vue (from pip.ts), so it can stay while its page is left with
    // picture in picture on; the page is only the address.
    { path: '/play/:id', name: 'play', component: { render: () => null }, meta: { bare: true } },
    { path: '/:rest(.*)', name: 'notfound', component: () => import('./views/NotFoundView.vue') },
  ],
  scrollBehavior,
});

// Signed out: every page but the sign-in leads there, and back after signing in.
// "Remember the last page" (Settings → Account): opened without an address, the app goes on where it was left
// (not into the player or a watch-together room). The page is kept in this browser, "vue-lastPage".
let first = true;
const KIDS_AWAY = new Set(['settings', 'downloads', 'stats', 'calendar', 'plugin', 'playlists', 'playlist', 'night', 'duplicates']);
router.beforeEach(to => {
  const wasFirst = first; first = false;
  if (wasFirst && session.me && to.fullPath === '/' && !location.hash.slice(2) && pref('rememberTab', '0') === '1') {
    let last = ''; try { last = localStorage.getItem('vue-lastPage') || ''; } catch { /* none */ }
    if (last && last !== '/' && !last.startsWith('/play') && !last.startsWith('/together')) return last;
  }
  if (!session.me && !to.meta.open) return { name: 'login', query: to.fullPath !== '/' ? { next: to.fullPath } : {} };
  if (session.me && (to.name === 'login' || to.meta.signedOut)) return { name: 'home' };
  if (to.meta.admin && !(session.me && session.me.admin)) return { name: 'home' };
  // Kids mode: not the settings and the grown-ups' pages.
  if (session.me && session.me.kids && KIDS_AWAY.has(String(to.name))) return { name: 'home' };
});

router.afterEach(to => { if (session.me && !to.meta.open) try { localStorage.setItem('vue-lastPage', to.fullPath); } catch { /* none */ } });

// A part of the app that is no longer there: the server got a new version while this page was open (its
// files have new names). Loading the page again gets the new version; once a minute at most, so a part
// that is really missing does not reload the page over and over.
router.onError((err, to) => {
  if (!/dynamically imported module|Importing a module script failed|error loading dynamically/i.test(String(err && (err as Error).message))) return;
  try {
    const last = Number(sessionStorage.getItem('vue-reloaded') || 0);
    if (Date.now() - last < 60000) return;
    sessionStorage.setItem('vue-reloaded', String(Date.now()));
  } catch { /* storage blocked: try once anyway */ }
  window.location.hash = '#' + to.fullPath;
  window.location.reload();
});
