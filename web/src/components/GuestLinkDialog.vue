<script setup lang="ts">
// "Guest link…" (admins): a link to one movie or episode for someone without an account (api::share), with how
// long it works, how often it may be started and a note who it is for. Below it, all links there are, to copy or end.
import { onMounted, ref } from 'vue';
import { api, type Item } from '../api';
import { fmtDateTime } from '../format';
import { t } from '../i18n';
import { toast } from '../toast';
import Modal from './Modal.vue';

interface Share { code: string, link: string, qr: string, title: string, season?: number | null, episode?: number | null, note: string, expiresAt: number, maxPlays: number, plays: number, active: boolean }
const props = defineProps<{ item: Item, name: string }>();
const emit = defineEmits<{ close: [] }>();
const days = ref(3);
const plays = ref(1);
const note = ref('');
const made = ref<Share | null>(null);
const shares = ref<Share[]>([]);
const publicUrl = ref(true);
const busy = ref(false);
const fail = (e: unknown) => toast((e as Error).message, 6000);

async function load() {
  try { const r = await api<{ shares: Share[], publicUrl: boolean }>('GET', '/api/shares'); shares.value = r.shares || []; publicUrl.value = r.publicUrl; } catch (e) { fail(e); }
}
onMounted(load);
async function make() {
  busy.value = true;
  try { made.value = await api<Share>('POST', '/api/shares', { item: props.item.id, days: days.value, plays: plays.value, note: note.value.trim() }); await load(); } catch (e) { fail(e); }
  busy.value = false;
}
async function copy(s: Share) {
  try { await navigator.clipboard.writeText(s.link); toast(t('Link copied')); } catch { toast(s.link, 10000); }
}
async function end(s: Share) {
  try { await api('DELETE', '/api/shares/' + s.code); if (made.value?.code === s.code) made.value = null; await load(); } catch (e) { fail(e); }
}
const label = (s: Share) => s.title + (s.episode ? ` ${t('S{n}', { n: s.season || 0 })}${t('E{n}', { n: s.episode })}` : '');
const used = (s: Share) => (s.maxPlays ? t('started {n} of {max} times', { n: s.plays, max: s.maxPlays }) : t('started {n} times', { n: s.plays }));
</script>

<template>
  <Modal :title="t('Guest link for “{title}”', { title: name })" @close="emit('close')">
    <template v-if="!made">
      <p class="dim">{{ t('Whoever has the link watches this title in the browser, without an account. They see nothing else of the server.') }}</p>
      <div class="form">
        <label for="gl-days">{{ t('Works for') }}</label>
        <div class="val"><select id="gl-days" v-model.number="days"><option v-for="d in [1, 3, 7, 30]" :key="d" :value="d">{{ d === 1 ? t('1 day') : t('{n} days', { n: d }) }}</option></select></div>
        <label for="gl-plays">{{ t('Can be started') }}</label>
        <div class="val"><select id="gl-plays" v-model.number="plays"><option v-for="n in [1, 2, 5, 0]" :key="n" :value="n">{{ n === 0 ? t('as often as they like') : n === 1 ? t('once') : t('{n} times', { n }) }}</option></select></div>
        <label for="gl-note">{{ t('Who it is for (only you see this)') }}</label>
        <div class="val"><input id="gl-note" v-model="note" maxlength="60"></div>
      </div>
    </template>
    <div v-else class="night-invite">
      <!-- An SVG the server made from the link. -->
      <div class="night-qr" v-html="made.qr"></div>
      <div>
        <p class="night-link">{{ made.link }}</p>
        <p class="dim">{{ t('The link works until {date}.', { date: fmtDateTime(made.expiresAt) }) }}</p>
      </div>
    </div>
    <p v-if="!publicUrl" class="dim small">{{ t('No public address is set in the server settings, so the link has the address you use right now. From outside your home it only works if that address can be reached from there.') }}</p>
    <template v-if="shares.length">
      <h3>{{ t('Guest links') }}</h3>
      <ul class="guest-links">
        <li v-for="s in shares" :key="s.code" :class="{ dim: !s.active }">
          <span><b>{{ label(s) }}</b><template v-if="s.note"> · {{ s.note }}</template><br>
            <span class="dim small">{{ used(s) }} · {{ t('until {date}', { date: fmtDateTime(s.expiresAt) }) }}</span></span>
          <button v-if="s.active" class="small" @click="copy(s)">{{ t('Copy link') }}</button>
          <button class="small" @click="end(s)">{{ t('End') }}</button>
        </li>
      </ul>
    </template>
    <template #actions>
      <button v-if="!made" class="primary" :disabled="busy" @click="make">{{ t('Create link') }}</button>
      <button v-else class="primary" @click="copy(made)">{{ t('Copy link') }}</button>
      <button @click="emit('close')">{{ t('Close') }}</button>
    </template>
  </Modal>
</template>
