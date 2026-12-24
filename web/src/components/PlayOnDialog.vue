<script setup lang="ts">
// "Play on …": the Lichtspiel apps of yours that are open right now (the Fire TV, a computer); choosing one
// starts the title there, where you left off (a show or season: its first unwatched episode). Then, or with
// "Remote control" beside a device that plays something, the dialog becomes its remote control.
import { onUnmounted, ref } from 'vue';
import { api, get, list, type Item } from '../api';
import { fmtTime } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';
import Icon from './Icon.vue';
import Modal from './Modal.vue';

type Player = { id: string; name: string; product: string; user: string; mine: boolean; playing?: string | null };
type State = { title?: string; subtitle?: string; position?: number; duration?: number; paused?: boolean; volume?: number; next?: string | null };
const props = defineProps<{ item?: Item }>();
const emit = defineEmits<{ close: [] }>();
const players = ref<Player[] | null>(null);
const error = ref('');
const remote = ref<Player | null>(null);
const state = ref<State | null>(null);
const online = ref(true);
const drag = ref<number | null>(null);
const dragVol = ref<number | null>(null);
const held: { position?: { value: number; at: number; until: number }; volume?: { value: number; at: number; until: number } } = {};
let timer = 0;

(async () => {
  try { players.value = (await api<{ players: Player[] }>('GET', '/api/players')).players || []; }
  catch (e) { error.value = (e as Error).message; }
})();

async function play(p: Player) {
  if (!props.item) { control(p); return; }
  try {
    const i = props.item;
    const leaves = ['show', 'season'].includes(i.type) ? list<Item>(await get(`/library/metadata/${i.id}/allLeaves`)) : [i];
    const target = leaves.find(x => !x.viewCount) || leaves[0];
    if (!target) { toast(t('Nothing to play')); return; }
    await api('POST', `/api/players/${encodeURIComponent(p.id)}/play`, { item: target.id });
    toast(t('Playing on {device}', { device: p.name }));
    control(p);
  } catch (e) { toast((e as Error).message); }
}

/** The remote control for [p]: asks every second what it plays. */
function control(p: Player) {
  remote.value = p;
  poll();
  clearInterval(timer);
  timer = window.setInterval(poll, 1000);
}
let asking = false;
async function poll() {
  const p = remote.value;
  if (!p || asking) return;
  asking = true;
  try {
    const r = await api<{ online: boolean; state: State | null }>('GET', `/api/players/${encodeURIComponent(p.id)}`);
    online.value = r.online;
    // A position or volume just sent wins for a few seconds: until the device has done it, it still reports the old one.
    const s = r.state, now = Date.now();
    if (s && held.position && now < held.position.until) s.position = held.position.value + (s.paused ? 0 : now - held.position.at);
    if (s && held.volume && now < held.volume.until) s.volume = held.volume.value;
    state.value = s;
  } catch (e) { error.value = (e as Error).message; }
  finally { asking = false; }
}
onUnmounted(() => clearInterval(timer));
function back() { clearInterval(timer); remote.value = null; state.value = null; }

async function send(action: string, value?: number) {
  const s = state.value;
  if (s) {
    if (action === 'toggle') s.paused = !s.paused;
    if (action === 'seek') s.position = value;
    if (action === 'skip') s.position = Math.max(0, (s.position || 0) + (value || 0));
    if (action === 'volume') s.volume = value;
    const at = Date.now(), until = at + 3000;
    if (action === 'seek' || action === 'skip') held.position = { value: s.position || 0, at, until };
    if (action === 'volume') held.volume = { value: value ?? 100, at, until };
  }
  try { await api('POST', `/api/players/${encodeURIComponent(remote.value!.id)}/command`, { action, value }); }
  catch (e) { toast((e as Error).message); }
}
function seekEnd(e: Event) { drag.value = null; send('seek', Number((e.target as HTMLInputElement).value)); }
function volEnd(e: Event) { dragVol.value = null; send('volume', Number((e.target as HTMLInputElement).value)); }
</script>

<template>
  <Modal :title="remote ? remote.name : item ? t('Play on …') : t('Remote control')" @close="emit('close')">
    <p v-if="error" class="err">{{ error }}</p>
    <template v-if="remote">
      <p v-if="!online" class="dim">{{ t('{device} is not reachable any more. Is the app open on it?', { device: remote.name }) }}</p>
      <p v-else-if="!state" class="dim">{{ t('Nothing is playing on {device}.', { device: remote.name }) }}</p>
      <div v-else class="remote">
        <h3>{{ state.title }}</h3>
        <p v-if="state.subtitle" class="dim">{{ state.subtitle }}</p>
        <template v-if="state.duration">
          <input type="range" class="full" min="0" :max="state.duration" :value="drag ?? state.position ?? 0"
            :aria-label="t('Position')" @input="drag = Number(($event.target as HTMLInputElement).value)" @change="seekEnd">
          <div class="times dim"><span>{{ fmtTime((drag ?? state.position ?? 0) / 1000) }}</span><span>-{{ fmtTime((state.duration - (drag ?? state.position ?? 0)) / 1000) }}</span></div>
        </template>
        <div class="buttons">
          <button :title="'-10 s'" @click="send('skip', -10000)">↺ 10</button>
          <button class="primary big" :title="state.paused ? t('Play') : t('Pause')" :aria-label="state.paused ? t('Play') : t('Pause')" @click="send('toggle')"><Icon :name="state.paused ? 'play' : 'pause'" /></button>
          <button :title="'+30 s'" @click="send('skip', 30000)">30 ↻</button>
        </div>
        <label class="po-volume dim">{{ t('Volume') }}
          <!-- Held while dragging, so the next answer from the device does not pull it back. -->
          <input type="range" min="0" max="100" :value="dragVol ?? state.volume ?? 100"
            @input="dragVol = Number(($event.target as HTMLInputElement).value)" @change="volEnd">
          <span class="po-vol-n">{{ Math.round(dragVol ?? state.volume ?? 100) }}</span>
        </label>
        <div class="buttons">
          <button v-if="state.next" @click="send('next')">⏭ {{ t('Next: {title}', { title: state.next }) }}</button>
          <button @click="send('stop')">■ {{ t('Stop') }}</button>
        </div>
      </div>
    </template>
    <template v-else>
      <p v-if="!players && !error" class="dim">{{ t('Loading…') }}</p>
      <p v-else-if="players && !players.length" class="dim">{{ t('No other device found. Open Lichtspiel on the TV, signed in with your account; it is listed while the app is open.') }}</p>
      <div v-else-if="players" class="po-devices">
        <div v-for="p in players" :key="p.id" class="po-device">
          <button class="menu-row" @click="play(p)">
            <b>{{ p.name }}</b> <span class="dim">{{ p.mine ? p.product : p.product + ' · ' + p.user }}</span>
            <span v-if="p.playing" class="dim playing">{{ t('plays “{title}”', { title: p.playing }) }}</span>
          </button>
          <button v-if="item && p.playing" :title="t('Remote control')" @click="control(p)">{{ t('Remote control') }}</button>
        </div>
      </div>
    </template>
    <template #actions>
      <button v-if="remote && players?.length" @click="back">{{ t('Back') }}</button>
      <button @click="emit('close')">{{ t('Close') }}</button>
    </template>
  </Modal>
</template>

<style scoped>
.po-devices { display: flex; flex-direction: column; gap: 4px; }
.po-device { display: flex; gap: 6px; align-items: stretch; }
.po-device .menu-row { flex: 1; text-align: left; display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: baseline; }
.playing { flex-basis: 100%; }
.remote { display: flex; flex-direction: column; gap: 10px; text-align: center; }
.remote h3 { margin: 0; }
.remote p { margin: 0; }
.times { display: flex; justify-content: space-between; font-size: 0.85em; }
.buttons { display: flex; gap: 10px; justify-content: center; flex-wrap: wrap; align-items: center; }
/* play / pause: its icon in the middle of the button */
.big { display: inline-flex; align-items: center; justify-content: center; min-width: 3.2em; }
.big .icon { width: 28px; height: 28px; }
.po-volume { display: flex; gap: 8px; align-items: center; justify-content: center; }
.po-vol-n { min-width: 2.5em; text-align: right; font-variant-numeric: tabular-nums; }
</style>
