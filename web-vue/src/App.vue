<script setup lang="ts">
// The frame around every page: the left menu (home and the libraries), the top bar with the search and
// who is signed in. Signed out, and in the player, only the page itself.
import { computed, defineAsyncComponent, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { pref, session, signOut, savePref } from './api';
import { fmtDateTime } from './format';
import { lang, packs, setLang, t } from './i18n';
import Icon from './components/Icon.vue';
import { loadPanels } from './plugins';
import { dl, loadDlCount } from './downloads';
import { toastRun, toastState } from './toast';
import { cardSize } from './cardSize';
import { checkInvites, declineInvite, invites } from './together';
import { activity, cancelJob, poke } from './activity';
import Modal from './components/Modal.vue';
import PlayOnDialog from './components/PlayOnDialog.vue';
import VersionDialog from './components/VersionDialog.vue';
import { applyLook } from './look';
import SideList from './components/SideList.vue';
import QueueChip from './components/QueueChip.vue';
import NoticeBell from './components/NoticeBell.vue';
import Avatar from './components/Avatar.vue';
import AvatarDialog from './components/AvatarDialog.vue';
import ActivityPanel from './components/ActivityPanel.vue';
import CommandPalette from './components/CommandPalette.vue';
import { playing } from './pip';
import { theme, toggleThemeMute } from './theme';
const PlayerView = defineAsyncComponent(() => import('./views/PlayerView.vue'));

// Where Lichtspiel's source code is public; a changed copy points it at its own.
const SOURCE_URL = 'https://github.com/TheBirdsAreSpies/lichtspiel';
const route = useRoute();
const router = useRouter();
const framed = computed(() => !!session.me && !route.meta.bare && !route.meta.open);
// Kids mode (set by an admin): bigger posters, and the menus without settings and the like.
const kids = computed(() => !!(session.me && session.me.kids));
const name = computed(() => (session.me && (session.me.display_name || session.me.username)) || '');
const serverName = computed(() => (session.status && session.status.name) || 'Lichtspiel');
watch(serverName, n => { document.title = n === 'Lichtspiel' ? n : `${n} · Lichtspiel`; }, { immediate: true });

const query = ref('');
// The box shows what the search page searches for (also when opened from an address), and empties elsewhere.
watch(() => [route.name, route.query.q], ([n, q]) => { if (n !== 'search') query.value = ''; else if (typeof q === 'string' && q !== query.value.trim()) query.value = q; }, { immediate: true });
let timer = 0;
// Typing searches after a short pause; Enter at once. One search is one step in the history, so emptying the box
// (its ×, too) goes back to the page it was typed on, as in the classic app; a search opened from an address: home.
function search(now = false) {
  clearTimeout(timer);
  const go = () => {
    const q = query.value.trim();
    const on = route.name === 'search';
    if (q) { if (!on) router.push({ name: 'search', query: { q } }); else if (q !== route.query.q) router.replace({ name: 'search', query: { q } }); return; }
    if (!on) return;
    const back = window.history.state?.back;
    if (typeof back === 'string' && !back.startsWith('/search')) router.back(); else router.replace('/');
  };
  if (now) go(); else timer = window.setTimeout(go, 350);
}

// The plugins' own pages in the left menu (asked for again after signing in as someone else).
watch(() => session.me && session.me.id, id => { if (id) { loadPanels(); loadDlCount(); poke(); } }, { immediate: true });
// Invitations to watch together, looked for every 15 seconds.
window.setInterval(() => { if (session.me) checkInvites(); }, 15000);
function joinInvite() { const inv = invites.shown; invites.shown = null; if (inv) router.push('/together/' + inv.code); }

const menuOpen = ref(false);
// The left menu folded to its icons (kept in this browser, as it suits the screen); the ☰ in the top bar folds
// it. On a phone the ☰ opens the menu over the page instead.
const navSmall = ref((() => { try { return localStorage.getItem('vue-navSmall') === '1'; } catch { return false; } })());
function burger() {
  if (matchMedia('(max-width: 760px)').matches) { sideOpen.value = !sideOpen.value; return; }
  navSmall.value = !navSmall.value;
  try { localStorage.setItem('vue-navSmall', navSmall.value ? '1' : '0'); } catch { /* storage blocked */ }
}
const sideOpen = ref(false);
watch(() => route.fullPath, () => { sideOpen.value = false; menuOpen.value = false; });

function chooseLang(code: string) {
  setLang(code);
  savePref('lang', code).catch(() => {});
}
async function out() {
  await signOut();
  router.push({ name: 'login' });
}
// The classic web app, kept as the choice in this browser (until "New web app" there); this page goes along.
function toClassic() {
  try { localStorage.setItem('webApp', 'classic'); } catch { /* storage blocked: opened once, the plain address stays this one */ }
  window.location.href = '/classic/' + window.location.hash;
}
// Signing out asks first; switching user goes straight to the sign-in (with the home profiles).
const askOut = ref(false);
const remoteOpen = ref(false);
const avatarOpen = ref(false); // "Profile picture…" in the menu at the top // "Remote control": the TV or another device with the app open
const palette = ref<InstanceType<typeof CommandPalette> | null>(null); // Ctrl+K, also from the menu
const paletteKey = computed(() => (/Mac|iPhone|iPad/.test(navigator.platform) ? '⌘K' : t('Ctrl') + '+K'));
// The look, as under Settings → Account (kept with the account).
const LOOKS: [string, string][] = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark'], ['oled', 'OLED (pure black)']];
const ACCENTS: [string, string][] = [['rose', 'Rose'], ['amber', 'Amber'], ['blue', 'Blue'], ['green', 'Green'], ['red', 'Red'], ['violet', 'Violet']];
function setLook(key: string, value: string) { savePref(key, value).catch(() => {}); applyLook(); }
// The tooltip of the activity at the top: every line, with the file a scan is on.
// A click on the bar opens what runs, what waits and what is planned (ActivityPanel).
const actOpen = ref(false);
const activityTitle = () => activity.lines.map(l => l.text + (l.title ? '\n' + l.title : '')).join('\n') || activity.last;
// A page with tabs in its address stays while they change (no new loading); any other address is a new page.
const pageKey = computed(() => (route.name === 'server' || route.name === 'settings' ? String(route.name) : route.path));
// The player: what /play/:id names. Leaving that page with picture in picture on keeps it (hidden, the
// video in the small window); otherwise leaving ends it. Coming back to the same title shows it again as it is.
watch(() => route.fullPath, () => {
  if (route.name === 'play') {
    const id = String(route.params.id);
    if (!(playing.small && playing.id === id)) playing.query = { ...route.query };
    playing.id = id; playing.small = false;
  } else if (playing.id && document.pictureInPictureElement) playing.small = true;
  else { playing.id = ''; playing.small = false; }
}, { immediate: true });
const playingLabel =computed(() => (activity.playing ? t('Dashboard · {n} playing now', { n: activity.playing }) : t('Dashboard · nothing is playing')));
</script>

<template>
  <div v-if="framed" class="frame" :class="{ 'side-open': sideOpen, 'nav-small': navSmall, kids }" :style="{ '--card-grid': (kids ? Math.max(cardSize, 220) : cardSize) + 'px' }">
    <header class="top">
      <button class="iconbtn burger" :aria-label="t('Menu')" :title="navSmall ? t('Expand the menu') : t('Collapse the menu to its icons')" @click="burger"><Icon name="menu" /></button>
      <RouterLink to="/" class="brand">
        <!-- The light beam of the classic app's logo. -->
        <svg viewBox="0 0 32 32" aria-hidden="true"><defs><linearGradient id="beam"><stop offset="0" style="stop-color: var(--accent)" stop-opacity=".95" /><stop offset="1" style="stop-color: var(--accent)" stop-opacity=".15" /></linearGradient></defs><path d="M4.5 16 27 4.5v23z" fill="url(#beam)" /><circle cx="4.5" cy="16" r="3.5" style="fill: var(--accent)" /><rect x="27.5" y="3.5" width="3.2" height="25" rx="1.6" style="fill: var(--accent)" /></svg>
        <span>{{ serverName }}</span>
      </RouterLink>
      <form class="search" role="search" @submit.prevent="search(true)">
        <Icon name="search" />
        <input v-model="query" type="search" :placeholder="t('Search')" :aria-label="t('Search')" @input="search()">
        <kbd class="search-kbd" aria-hidden="true">{{ paletteKey.replace('+', ' ') }}</kbd>
      </form>
      <div v-if="activity.busy || activity.last" class="activity" :class="{ open: actOpen }" :title="actOpen ? '' : activityTitle()" role="button" tabindex="0" :aria-expanded="actOpen" @click="!($event.target as Element).closest('button') && (actOpen = !actOpen)" @keydown.enter.self="actOpen = !actOpen">
        <template v-if="activity.busy">
          <span class="spin"></span>
          <!-- One line per task (its text and its bar stay together); the lines stack, "Cancel" sits beside them. -->
          <span class="actlines">
            <span v-for="(l, i) in activity.lines" :key="i" class="actline">
              <span class="txt">{{ l.text }}</span><span v-if="l.pct !== undefined" class="pbar"><i :style="{ width: l.pct + '%' }"></i></span>
            </span>
          </span>
          <button v-if="activity.canCancel" class="small" @click.stop="cancelJob">{{ t('Cancel') }}</button>
        </template>
        <span v-else class="txt">{{ activity.last }}</span>
      </div>
      <Modal v-if="askOut" :title="t('Sign out on this device?')" @close="askOut = false">
        <template #actions><button class="primary" @click="askOut = false; out()">{{ t('Sign out') }}</button><button @click="askOut = false">{{ t('Cancel') }}</button></template>
      </Modal>
      <!-- Phones have no room for the bar: a turning ring while something runs opens the same panel. -->
      <button v-if="activity.busy" type="button" class="iconbtn actmini" :class="{ on: actOpen }" :title="activityTitle()" :aria-label="t('Running now')" :aria-expanded="actOpen" @click="actOpen = !actOpen"><span class="spin"></span></button>
      <ActivityPanel v-if="actOpen" @close="actOpen = false" />
      <!-- The owner's way to the dashboard, with how many play now (also on phones, where the activity is hidden). -->
      <RouterLink v-if="session.me && session.me.admin" to="/dashboard" class="npbtn" :class="{ live: (activity.playing || 0) > 0 }" active-class="on"
        :title="playingLabel" :aria-label="playingLabel">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2 12h4l3-8 6 16 3-8h4" /></svg><b v-if="activity.playing">{{ activity.playing }}</b>
      </RouterLink>
      <!-- While a page's theme music plays: mutes it and unmutes it again. -->
      <button v-if="theme.playing" type="button" class="themebtn" :title="theme.muted ? t('Theme music on') : t('Mute theme music')" :aria-label="theme.muted ? t('Theme music on') : t('Mute theme music')" @click="toggleThemeMute"><Icon :name="theme.muted ? 'mute' : 'vol'" /></button>
      <NoticeBell />
      <QueueChip />
      <div class="who">
        <button class="userbtn" aria-haspopup="menu" :aria-expanded="menuOpen" @click="menuOpen = !menuOpen">
          <Avatar :name="name" :avatar="session.me?.avatar" :url="session.me?.avatar_url" /><span class="nm">{{ name }}</span>
        </button>
        <div v-if="menuOpen" class="menu" role="menu" @click.stop>
          <!-- In groups, the same as the classic app's menu (web/app.js): who, the look, settings, devices, the other app, the account. -->
          <div class="menu-head menu-name">{{ name }}</div>
          <hr>
          <template v-if="!kids">
          <div class="menu-head">{{ t('Appearance') }}</div>
          <label class="menu-row">
            {{ t('Language') }}
            <select :value="lang" @change="chooseLang(($event.target as HTMLSelectElement).value)">
              <option v-for="(p, code) in packs" :key="code" :value="code">{{ p.name }}</option>
            </select>
          </label>
          <label class="menu-row">
            {{ t('Theme') }}
            <select :value="pref('theme', 'system')" @change="setLook('theme', ($event.target as HTMLSelectElement).value)"><option v-for="[v, l] in LOOKS" :key="v" :value="v">{{ t(l) }}</option></select>
          </label>
          <label class="menu-row">
            {{ t('Accent color') }}
            <select :value="pref('accent', 'rose')" @change="setLook('accent', ($event.target as HTMLSelectElement).value)"><option v-for="[v, l] in ACCENTS" :key="v" :value="v">{{ t(l) }}</option></select>
          </label>
          <hr>
          <button class="menu-row" role="menuitem" @click="menuOpen = false; avatarOpen = true">{{ t('Profile picture…') }}</button>
          <RouterLink class="menu-row" to="/settings" @click="menuOpen = false">{{ t('Settings') }}</RouterLink>
          <button class="menu-row" role="menuitem" @click="menuOpen = false; palette?.show()">{{ t('Command palette') }} <kbd class="menu-kbd">{{ paletteKey }}</kbd></button>
          <hr>
          <div class="menu-head">{{ t('Devices') }}</div>
          <RouterLink class="menu-row" to="/settings/devices" @click="menuOpen = false">{{ t('Sign in a device') }}</RouterLink>
          <button class="menu-row" role="menuitem" @click="menuOpen = false; remoteOpen = true">{{ t('Remote control') }}</button>
          <hr>
          <a class="menu-row" href="/" @click.prevent="toClassic">{{ t('Classic web app') }}</a>
          <hr>
          </template>
          <button class="menu-row" role="menuitem" @click="menuOpen = false; out()">{{ t('Switch user') }}</button>
          <button class="menu-row" role="menuitem" @click="menuOpen = false; askOut = true">{{ t('Sign out') }}</button>
        </div>
      </div>
    </header>
    <nav class="side" :aria-label="t('Libraries')">
      <RouterLink to="/" class="nav" exact-active-class="on" :title="t('Home')"><Icon name="home" /><span>{{ t('Home') }}</span></RouterLink>
      <RouterLink to="/watchlist" class="nav" active-class="on" :title="t('Watchlist')"><Icon name="mark" /><span>{{ t('Watchlist') }}</span></RouterLink>
      <RouterLink v-if="session.me && session.me.can_download" to="/downloads" class="nav" active-class="on" :title="t('Downloads')"><Icon name="download" /><span>{{ t('Downloads') }}</span><small v-if="dl.busy" class="nav-count" :title="t('{n} being converted', { n: dl.busy })">{{ dl.busy }}</small></RouterLink>
      <SideList />
      <template v-if="session.me && session.me.admin">
        <div class="nav-head">{{ t('Server') }}</div>
        <RouterLink to="/dashboard" class="nav" active-class="on" :title="t('Dashboard')"><Icon name="dashboard" /><span>{{ t('Dashboard') }}</span></RouterLink>
        <RouterLink to="/server" class="nav" :class="{ on: route.name === 'server' }" active-class="on" :title="t('Server settings')"><Icon name="dns" /><span>{{ t('Server settings') }}</span></RouterLink>
        <RouterLink to="/libraries" class="nav" active-class="on" :title="t('Libraries')"><Icon name="folder" /><span>{{ t('Libraries') }}</span></RouterLink>
        <RouterLink to="/users" class="nav" active-class="on" :title="t('Users & invites')"><Icon name="people" /><span>{{ t('Users & invites') }}</span></RouterLink>
        <RouterLink to="/reports" class="nav" active-class="on" :title="t('Reported problems')"><Icon name="flag" /><span>{{ t('Reported problems') }}</span></RouterLink>
        <RouterLink to="/plugins" class="nav" active-class="on" :title="t('Plugins')"><Icon name="extension" /><span>{{ t('Plugins') }}</span></RouterLink>
      </template>
      <div class="nav-head"></div>
      <RouterLink v-if="!kids" to="/settings" class="nav" active-class="on" :title="t('Settings')"><Icon name="settings" /><span>{{ t('Settings') }}</span></RouterLink>
      <!-- The version, and where its source code is (the AGPL asks a server to offer it to the people using it). -->
      <div v-if="session.status" class="ver">
        <span :title="session.status.built_at ? t('Built {when}', { when: fmtDateTime(session.status.built_at) }) : undefined">Lichtspiel {{ session.status.version }}<template v-if="session.status.build"> · {{ session.status.build }}</template></span><br>
        <a :href="SOURCE_URL" target="_blank" rel="noopener">{{ t('Source code (AGPL)') }}</a>
      </div>
    </nav>
    <div v-if="sideOpen" class="scrim" @click="sideOpen = false"></div>
    <main class="main" @click="menuOpen = false">
      <RouterView :key="pageKey" />
    </main>
    <!-- Phones: a bar at the bottom instead of the side menu; "Menu" opens the side menu with the rest. -->
    <nav class="tabbar" :aria-label="t('Menu')">
      <RouterLink to="/" exact-active-class="on"><Icon name="home" /><span>{{ t('Home') }}</span></RouterLink>
      <RouterLink to="/watchlist" active-class="on"><Icon name="mark" /><span>{{ t('Watchlist') }}</span></RouterLink>
      <RouterLink v-if="!kids" to="/playlists" :class="{ on: route.name === 'playlist' }" active-class="on"><Icon name="playlist" /><span>{{ t('Playlists') }}</span></RouterLink>
      <button type="button" :class="{ on: sideOpen }" :aria-expanded="sideOpen" @click="sideOpen = !sideOpen"><Icon name="menu" /><span>{{ t('Menu') }}</span></button>
    </nav>
  </div>
  <RouterView v-else :key="route.path" />
  <!-- (Keyed by the title: the next episode is a new player.) -->
  <PlayerView v-if="playing.id && session.me" :id="playing.id" :key="playing.id" :query="playing.query" />
  <div v-if="toastState.text" :key="toastState.n" class="toast" role="status">{{ toastState.text }}<button v-if="toastState.action" class="small toast-act" @click="toastRun">{{ toastState.action.label }}</button></div>
  <PlayOnDialog v-if="remoteOpen" @close="remoteOpen = false" />
  <AvatarDialog v-if="avatarOpen && session.me" path="/api/me/avatar" :name="name" @close="avatarOpen = false" @saved="v => { if (session.me) { session.me.avatar = v.avatar; session.me.avatar_url = v.avatar_url; } }" />
  <VersionDialog />
  <CommandPalette v-if="session.me" ref="palette" />
  <Modal v-if="invites.shown" :title="t('Watch together')" @close="invites.shown = null">
    <p>{{ t('{by} asks you to watch “{title}” together.', { by: invites.shown.by, title: invites.shown.title }) }}</p>
    <p v-if="invites.shown.members.some(n => n !== invites.shown!.by)" class="dim">{{ t('Also there: {names}', { names: invites.shown.members.filter(n => n !== invites.shown!.by).join(', ') }) }}</p>
    <template #actions>
      <button class="primary" @click="joinInvite">{{ t('▶ Join') }}</button>
      <button @click="declineInvite(invites.shown)">{{ t('No, thanks') }}</button>
    </template>
  </Modal>
</template>
