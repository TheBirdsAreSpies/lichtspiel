<script setup lang="ts">
// One address of the API page, opened: who may call it, its query parameters, an example body and answer
// (real answers of a test server with a small library, from src/api/routes/docs_details.json), other
// addresses that do the same, the call as curl, and for most GET addresses "Try it": the address as typed,
// sent with this browser's token, the answer shown below.
import { computed, onBeforeUnmount, ref } from 'vue';
import { session } from '../api';
import { fmtNum } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';

export interface ApiRouteInfo {
  method: string, path: string, description: string, auth?: string, params?: Record<string, string>,
  body?: unknown, returns?: unknown, also?: string[], example?: string, try?: boolean,
}
const props = defineProps<{ r: ApiRouteInfo }>();

const AUTH: Record<string, string> = { none: 'No sign-in', user: 'Signed in', admin: 'Admins only' };
const pretty = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v, null, 2));
const hasParams = computed(() => !!props.r.params && Object.keys(props.r.params).length > 0);
const curl = computed(() => {
  const r = props.r, parts = ['curl'];
  if (r.method !== 'GET') parts.push('-X ' + r.method);
  if (r.auth !== 'none') parts.push('-H "X-Token: <token>"');
  if (r.body !== undefined) parts.push('-H "Content-Type: application/json"', `-d '${JSON.stringify(r.body)}'`);
  parts.push(`"${location.origin}${r.example || r.path}"`);
  return parts.join(' ');
});
async function copy() {
  try { await navigator.clipboard.writeText(curl.value); toast(t('Copied')); } catch { toast(t('Copying is not possible here'), 4000); }
}

// ---- trying it: GET only, the address as typed, with this browser's token
interface Result { status: number, type: string, size: number, ms: number, text?: string, image?: string }
const address = ref(props.r.example || props.r.path);
const busy = ref(false);
const result = ref<Result | null>(null);
const unfilled = computed(() => /\{[^}]+\}/.test(address.value));
const MAX = 60000;
let picture = '';
function dropPicture() { if (picture) { URL.revokeObjectURL(picture); picture = ''; } }
async function run() {
  if (busy.value || !address.value.startsWith('/')) return;
  busy.value = true;
  dropPicture();
  const at = performance.now();
  try {
    const res = await fetch(address.value, { headers: props.r.auth === 'none' ? { Accept: 'application/json' } : { 'X-Token': session.token, Accept: 'application/json' } });
    const type = (res.headers.get('Content-Type') || '').split(';')[0];
    const blob = await res.blob();
    const out: Result = { status: res.status, type, size: blob.size, ms: Math.round(performance.now() - at) };
    if (type.startsWith('image/')) { picture = URL.createObjectURL(blob); out.image = picture; }
    else if (/json|xml|mpegurl|^text\//.test(type)) {
      let text = await blob.text();
      if (type.includes('json')) { try { text = JSON.stringify(JSON.parse(text), null, 2); } catch { /* as it came */ } }
      out.text = text.length > MAX ? text.slice(0, MAX) + '\n…' : text;
    }
    result.value = out;
  } catch (e) {
    result.value = { status: 0, type: '', size: 0, ms: 0, text: (e as Error).message };
  } finally { busy.value = false; }
}
onBeforeUnmount(dropPicture);
const size = (b: number) => (b >= 1e6 ? fmtNum(b / 1e6, 1) + ' MB' : b >= 1000 ? fmtNum(b / 1000, 1) + ' kB' : t('{n} bytes', { n: b }));
</script>

<template>
  <div class="api-detail">
    <p class="api-meta">
      <span class="tag" :class="{ admin: r.auth === 'admin', open: r.auth === 'none' }">{{ t(AUTH[r.auth || 'user'] || AUTH.user) }}</span>
      <span v-if="r.also && r.also.length" class="dim">{{ t('Also at: ') }}<template v-for="(a, i) in r.also" :key="a">{{ i ? ', ' : '' }}<code>{{ a }}</code></template></span>
    </p>
    <template v-if="hasParams">
      <h4>{{ t('Query parameters') }}</h4>
      <table class="table api-params">
        <tbody><tr v-for="(d, k) in r.params" :key="k"><td><code>{{ k }}</code></td><td class="dim">{{ d }}</td></tr></tbody>
      </table>
    </template>
    <template v-if="r.body !== undefined">
      <h4>{{ t('Body (example)') }}</h4>
      <pre class="api-pre">{{ pretty(r.body) }}</pre>
    </template>
    <template v-if="r.returns !== undefined">
      <h4>{{ t('Answer (example)') }}</h4>
      <pre class="api-pre">{{ pretty(r.returns) }}</pre>
    </template>
    <h4>{{ t('As curl') }} <button class="small" @click="copy">{{ t('Copy') }}</button></h4>
    <pre class="api-pre">{{ curl }}</pre>
    <template v-if="r.try">
      <h4>{{ t('Try it') }}</h4>
      <div class="api-try">
        <code class="m-get">GET</code>
        <input v-model="address" class="grow" spellcheck="false" :aria-label="t('Address')" @keydown.enter="run">
        <button class="primary small" :disabled="busy || !address.startsWith('/')" @click="run">{{ busy ? t('Sending…') : t('Send') }}</button>
      </div>
      <p v-if="unfilled" class="dim small">{{ t('Put real values in place of the parts in braces first (an id from your library).') }}</p>
      <template v-if="result">
        <p class="dim small">{{ result.status ? [result.status, result.type || '—', size(result.size), result.ms + ' ms'].join(' · ') : t('No answer') }}</p>
        <img v-if="result.image" :src="result.image" class="api-img" alt="">
        <pre v-else-if="result.text !== undefined" class="api-pre">{{ result.text }}</pre>
      </template>
    </template>
  </div>
</template>
