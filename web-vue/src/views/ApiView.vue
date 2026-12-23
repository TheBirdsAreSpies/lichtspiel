<script setup lang="ts">
// The API (owner; a tab of the server settings, embedded: without its own title): everything the app does goes through the JSON API (GET /api/docs lists it), so
// scripts can do the same. One's own token (shown on request, rotated, extra tokens for scripts), the
// filter fields, and every address by group with a search. An address opens with a click (ApiRoute.vue): who may
// call it, its parameters, an example body and answer, the call as curl, and for GET "Try it".
import { computed, onMounted, ref } from 'vue';
import { api, get, renewTickets, saveToken, session } from '../api';
import { fmtDateTime } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';
import AskDialog from '../components/AskDialog.vue';
import ApiRoute, { type ApiRouteInfo } from '../components/ApiRoute.vue';
import Modal from '../components/Modal.vue';
import Skeleton from '../components/Skeleton.vue';

defineProps<{ embedded?: boolean }>();
interface Docs { auth: string, groups: { name: string, routes: ApiRouteInfo[] }[] }
interface Token { id: string, device?: string, created_at: number, current?: boolean }
interface Filters { fields: { field: string }[], url_shortcuts: Record<string, string> }

const docs = ref<Docs | null>(null);
const filters = ref<Filters | null>(null);
const tokens = ref<Token[] | null>(null);
const error = ref('');
const shown = ref(false);
const query = ref('');
const open = ref<Record<string, boolean>>({});

async function loadTokens() {
  try { tokens.value = (await get<{ tokens: Token[] }>('/api/tokens')).tokens; } catch (e) { error.value = (e as Error).message; }
}
onMounted(async () => {
  loadTokens();
  get<Filters>('/api/filters').then(f => { filters.value = f; }).catch(() => {});
  try { docs.value = await get<Docs>('/api/docs'); } catch (e) { error.value = (e as Error).message; }
});

// The groups with the addresses the search finds (all of them, opened, while searching).
const groups = computed(() => {
  const q = query.value.trim().toLowerCase();
  return (docs.value ? docs.value.groups : []).map(g => ({
    name: g.name, total: g.routes.length,
    routes: q ? g.routes.filter(r => `${r.method} ${r.path} ${r.description} ${Object.keys(r.params || {}).join(' ')} ${(r.also || []).join(' ')}`.toLowerCase().includes(q)) : g.routes,
  })).filter(g => g.routes.length);
});
const setAll = (v: boolean) => { open.value = Object.fromEntries((docs.value ? docs.value.groups : []).map(g => [g.name, v])); };
const isOpen = (name: string) => !!query.value.trim() || !!open.value[name];
function toggled(name: string, e: Event) { if (!query.value.trim()) open.value[name] = (e.target as HTMLDetailsElement).open; }
// The addresses opened to their details.
const opened = ref(new Set<string>());
const rkey = (r: ApiRouteInfo) => r.method + ' ' + r.path;
function flip(r: ApiRouteInfo) { const s = new Set(opened.value); if (s.has(rkey(r))) s.delete(rkey(r)); else s.add(rkey(r)); opened.value = s; }

// ---- tokens
const revoking = ref<Token | null>(null);
async function revoke() {
  const k = revoking.value; if (!k) return;
  revoking.value = null;
  try { await api('DELETE', '/api/tokens/' + encodeURIComponent(k.id)); toast(t('Token revoked')); loadTokens(); } catch (e) { toast((e as Error).message, 6000); }
}
const rotating = ref<boolean | null>(null);
async function rotate() {
  const all = !!rotating.value;
  rotating.value = null;
  try {
    const r = await api<{ token: string, revoked: number }>('POST', '/api/tokens/rotate', { all });
    saveToken(r.token); shown.value = false; renewTickets();
    toast(all ? t('New token made; {n} other sign-in(s) ended', { n: r.revoked - 1 }) : t('New token made; the old one no longer works'));
    loadTokens();
  } catch (e) { toast((e as Error).message, 6000); }
}
const naming = ref(false);
const made = ref('');
async function newToken(name: string | null) {
  naming.value = false;
  if (name === null) return;
  try { made.value = (await api<{ token: string }>('POST', '/api/tokens', { device: name })).token; loadTokens(); } catch (e) { toast((e as Error).message, 6000); }
}
const tokenAsk = t('Name for the new token (e.g. "backup script")');
// An address in its parts, each with the "/" before it.
const pathParts = (p: string) => p.split(/(?=[/])/);
const example = computed(() => `curl -H "X-Token: <token>" ${location.origin}/library/sections`);
</script>

<template>
  <div>
    <h1 v-if="!embedded">{{ t('API') }}</h1>
    <p v-if="docs">{{ t('Everything this app does goes through this JSON API, so other apps and scripts can do the same. ') }}{{ docs.auth }}.</p>
    <p v-if="docs" class="dim">{{ t('Click an address for what it takes and gives back, with examples and the call as curl; most GET addresses can be tried right here. The example answers come from a small test library.') }}</p>
    <p v-if="error" class="err">{{ error }}</p>
    <section class="panel">
      <p>
        {{ t('Your token: ') }}<code>{{ shown ? session.token : '••••••••' }}</code>
        <span class="actions inline">
          <button class="small" @click="shown = !shown">{{ shown ? t('Hide') : t('Show') }}</button>
          <button class="small" @click="rotating = false">{{ t('Rotate token') }}</button>
          <button class="small" @click="rotating = true">{{ t('Rotate and sign out everywhere else') }}</button>
          <button class="small" @click="naming = true">{{ t('New token for a script') }}</button>
        </span>
      </p>
      <p class="dim">{{ t('Example: ') }}<code>{{ example }}</code></p>
      <Skeleton v-if="tokens === null" :n="6" />
      <div v-else class="table-wrap">
        <table class="table backups tokens">
          <tbody><tr v-for="k in tokens" :key="k.id">
            <td><code>{{ k.id }}</code></td>
            <td>{{ k.device || t('Web app') }}<span v-if="k.current" class="tag here">{{ t('this device') }}</span></td>
            <td class="dim nowrap">{{ fmtDateTime(k.created_at) }}</td>
            <td><button v-if="!k.current" class="small" @click="revoking = k">{{ t('Revoke') }}</button></td>
          </tr></tbody>
        </table>
      </div>
    </section>
    <section v-if="filters" class="panel">
      <b>{{ t('Filters') }}</b>
      <p class="dim">
        {{ t('Browsing, playlist contents and smart playlists share the same fields: ') }}<template v-for="(f, i) in filters.fields" :key="f.field">{{ i ? ' ' : '' }}<code>{{ f.field }}</code></template>{{ t('. In addresses: ') }}
        <template v-for="(v, k) in filters.url_shortcuts" :key="k"><code>{{ k }}</code> {{ v }}; </template>
      </p>
    </section>
    <div class="api-tools">
      <input v-model="query" type="search" :placeholder="t('Find an address…')" :aria-label="t('Find an address…')">
      <button class="small" @click="setAll(true)">{{ t('Open all') }}</button>
      <button class="small" @click="setAll(false)">{{ t('Close all') }}</button>
    </div>
    <Skeleton v-if="!docs && !error" :n="6" />
    <details v-for="g in groups" :key="g.name" class="panel apigroup" :open="isOpen(g.name)" @toggle="toggled(g.name, $event)">
      <summary><b>{{ g.name }}</b><span class="dim"> · {{ g.total }}</span></summary>
      <div class="table-wrap">
        <table class="table">
          <tbody><template v-for="r in g.routes" :key="rkey(r)">
            <tr class="api-row" :class="{ open: opened.has(rkey(r)) }" tabindex="0" :aria-expanded="opened.has(rkey(r))" @click="flip(r)" @keydown.enter="flip(r)">
              <td class="api-m"><code :class="'m-' + r.method.toLowerCase()">{{ r.method }}</code></td>
              <!-- (A long address goes on in a second line before a "/", not in the middle of a word.) -->
              <td class="api-p"><code><template v-for="(s, i) in pathParts(r.path)" :key="i"><wbr v-if="i">{{ s }}</template></code></td>
              <td class="dim">{{ r.description }}</td>
            </tr>
            <tr v-if="opened.has(rkey(r))" class="api-open"><td colspan="3"><ApiRoute :r="r" /></td></tr>
          </template></tbody>
        </table>
      </div>
    </details>
    <p v-if="docs && !groups.length" class="empty">{{ t('Nothing found.') }}</p>

    <Modal v-if="revoking" :title="t('Revoke this token? The device using it is signed out.')" @close="revoking = null">
      <p><code>{{ revoking.id }}</code> · {{ revoking.device || t('Web app') }}</p>
      <template #actions>
        <button class="danger" @click="revoke">{{ t('Revoke') }}</button>
        <button @click="revoking = null">{{ t('Cancel') }}</button>
      </template>
    </Modal>
    <Modal v-if="rotating !== null" :title="t('Rotate token')" @close="rotating = null">
      <p>{{ rotating ? t('Make a new token and sign out every other device and script?') : t('Make a new token? Scripts using the old one stop working.') }}</p>
      <template #actions>
        <button class="primary" @click="rotate">{{ t('Rotate token') }}</button>
        <button @click="rotating = null">{{ t('Cancel') }}</button>
      </template>
    </Modal>
    <AskDialog v-if="naming" :title="tokenAsk" :ok="t('Create')" @done="newToken" />
    <Modal v-if="made" :title="t('Copy the new token now; it is not shown again:')" @close="made = ''">
      <input :value="made" class="full" readonly @focus="($event.target as HTMLInputElement).select()">
      <template #actions><button class="primary" @click="made = ''">{{ t('Done') }}</button></template>
    </Modal>
  </div>
</template>
