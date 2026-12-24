<script setup lang="ts">
// Settings → Devices: the browsers, apps and scripts signed in to your account (GET /api/tokens), the one
// used last first; any but this one can be signed out.
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { api, get } from '../../api';
import { lang, t } from '../../i18n';
import LinkForm from '../LinkForm.vue';
import Modal from '../Modal.vue';
import Skeleton from '../Skeleton.vue';

interface Token { id: string, device?: string, last_device?: string, last_used?: number, last_ip?: string, created_at: number, current?: boolean }
const tokens = ref<Token[] | null>(null);
const error = ref('');
const asking = ref<Token | null>(null);

async function load() {
  try {
    const r = await get<{ tokens: Token[] }>('/api/tokens');
    tokens.value = r.tokens.sort((a, b) => (b.last_used || b.created_at) - (a.last_used || a.created_at));
  } catch (e) { error.value = (e as Error).message; }
}
onMounted(load);
async function signOut(k: Token) {
  asking.value = null;
  try { await api('DELETE', '/api/tokens/' + encodeURIComponent(k.id)); await load(); } catch (e) { error.value = (e as Error).message; }
}
// The Android app the server hands out at /app.apk (fetched from GitHub, connect/app_release.rs).
interface AppInfo { ready: boolean, version?: string, size?: number, fetching?: boolean, error?: string, repo?: string, url?: string, qr?: string }
const appInfo = ref<AppInfo | null>(null);
let appTimer = 0, alive = true;
async function loadApp(again = 0) {
  try {
    appInfo.value = await get<AppInfo>('/api/app');
    // The first time the server fetches it in the background: look again a few times (while the page is open).
    if (alive && !appInfo.value.ready && !appInfo.value.error && again < 20) appTimer = window.setTimeout(() => loadApp(again + 1), 3000);
  } catch { appInfo.value = null; }
}
onMounted(() => loadApp());
onBeforeUnmount(() => { alive = false; clearTimeout(appTimer); });
const mb = (n?: number) => (n ? (n / 1048576).toFixed(0) + ' MB' : '');
const when = (s?: number) => (s ? new Date(s * 1000).toLocaleString(lang.value, { dateStyle: 'medium', timeStyle: 'short' }) : '–');
</script>

<template>
  <section class="panel">
    <h2>{{ t('Active devices') }}</h2>
    <p class="dim">{{ t('Browsers, apps and scripts that are signed in to your account.') }}</p>
    <p v-if="error" class="err">{{ error }}</p>
    <Skeleton v-if="tokens === null" :n="3" />
    <p v-else-if="!tokens.length" class="dim">{{ t('No devices.') }}</p>
    <div v-else class="devices">
      <div v-for="k in tokens" :key="k.id" class="device">
        <div class="grow">
          <b>{{ k.last_device || k.device || t('Web app') }}</b>
          <span v-if="k.current" class="tag here">{{ t('this device') }}</span>
          <div v-if="k.device && k.last_device && k.device !== k.last_device" class="dim">{{ k.device }}</div>
          <div class="dim small">
            {{ t('Last used') }}: {{ when(k.last_used) }}<template v-if="k.last_ip"> · {{ k.last_ip }}</template> · {{ t('Signed in') }}: {{ when(k.created_at) }}
          </div>
        </div>
        <button v-if="!k.current" class="danger" @click="asking = k">{{ t('Sign out') }}</button>
      </div>
    </div>
    <Modal v-if="asking" :title="t('Sign this device out? It has to sign in again.')" @close="asking = null">
      <p><b>{{ asking.last_device || asking.device || t('Web app') }}</b></p>
      <template #actions>
        <button class="danger" @click="signOut(asking)">{{ t('Sign out') }}</button>
        <button @click="asking = null">{{ t('Cancel') }}</button>
      </template>
    </Modal>
    <h2 class="gap-top">{{ t('Sign in a device') }}</h2>
    <LinkForm />
    <template v-if="appInfo">
      <h2 class="gap-top">{{ t('The app') }}</h2>
      <p class="dim">{{ t('On an Android phone or tablet, or a Fire TV: open this address, or type it into Downloader on the Fire TV. The server fetches the app from the newest release on GitHub.') }}</p>
      <div v-if="appInfo.ready" class="app-get">
        <div v-if="appInfo.qr" class="qr" v-html="appInfo.qr"></div>
        <div>
          <p v-if="appInfo.url"><b class="addr">{{ appInfo.url }}</b></p>
          <p class="dim">{{ t('Version') }} {{ appInfo.version }}<template v-if="appInfo.size"> · {{ mb(appInfo.size) }}</template></p>
          <a class="btn" href="/app.apk" download>{{ t('Download') }}</a>
        </div>
      </div>
      <p v-else-if="appInfo.error" class="dim">{{ t('The app is not available yet: {error}', { error: appInfo.error }) }}</p>
      <p v-else class="dim">{{ t('The server is fetching the app from GitHub …') }}</p>
      <p v-if="appInfo.repo" class="dim small">
        {{ t('iPhone and iPad: the app is in the releases on GitHub; install it with AltStore or Sideloadly.') }}
        <a :href="`https://github.com/${appInfo.repo}/releases/latest`" target="_blank" rel="noopener">{{ t('Releases on GitHub') }}</a>
      </p>
    </template>
  </section>
</template>

<style scoped>
.app-get { display: flex; gap: 20px; align-items: center; flex-wrap: wrap; margin: 8px 0; }
.app-get .qr { width: 160px; height: 160px; margin: 0; flex: none; }
.addr { user-select: all; word-break: break-all; }
a.btn { text-decoration: none; }
</style>
