<script setup lang="ts">
// "Play on …": the Lichtspiel apps of yours that are open right now (the Fire TV, a computer); choosing one
// starts the title there, where you left off (a show or season: its first unwatched episode).
import { ref } from 'vue';
import { api, get, list, type Item } from '../api';
import { t } from '../i18n';
import { toast } from '../toast';
import Modal from './Modal.vue';

type Player = { id: string; name: string; product: string; user: string; mine: boolean };
const props = defineProps<{ item: Item }>();
const emit = defineEmits<{ close: [] }>();
const players = ref<Player[] | null>(null);
const error = ref('');

(async () => {
  try { players.value = (await api<{ players: Player[] }>('GET', '/api/players')).players || []; }
  catch (e) { error.value = (e as Error).message; }
})();

async function play(p: Player) {
  try {
    const i = props.item;
    const leaves = ['show', 'season'].includes(i.type) ? list<Item>(await get(`/library/metadata/${i.id}/allLeaves`)) : [i];
    const target = leaves.find(x => !x.viewCount) || leaves[0];
    if (!target) { toast(t('Nothing to play')); return; }
    await api('POST', `/api/players/${encodeURIComponent(p.id)}/play`, { item: target.id });
    toast(t('Playing on {device}', { device: p.name }));
    emit('close');
  } catch (e) { toast((e as Error).message); }
}
</script>

<template>
  <Modal :title="t('Play on …')" @close="emit('close')">
    <p v-if="error" class="err">{{ error }}</p>
    <p v-else-if="!players" class="dim">{{ t('Loading…') }}</p>
    <p v-else-if="!players.length" class="dim">{{ t('No other device found. Open Lichtspiel on the TV, signed in with your account; it is listed while the app is open.') }}</p>
    <div v-else class="players">
      <button v-for="p in players" :key="p.id" class="menu-row" @click="play(p)">
        <b>{{ p.name }}</b> <span class="dim">{{ p.mine ? p.product : p.product + ' · ' + p.user }}</span>
      </button>
    </div>
    <template #actions>
      <button @click="emit('close')">{{ t('Close') }}</button>
    </template>
  </Modal>
</template>

<style scoped>
.players { display: flex; flex-direction: column; gap: 4px; }
.players .menu-row { text-align: left; display: flex; gap: 8px; align-items: baseline; }
</style>
