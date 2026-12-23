<script setup lang="ts">
// Guests without an account in a "Watch together" room (api::guest_room): a link with a QR code, whether they
// may also play, pause and jump, and ending it. Shown to who may ask guests in (session.me.guest_rooms).
import { ref } from 'vue';
import { api } from '../api';
import { t } from '../i18n';
import { toast } from '../toast';

interface Guests { link: string, qr: string, control: boolean, guests: number }
interface Answer { guest: Guests | null, publicUrl: boolean }
const props = defineProps<{ code: string }>();
const guest = ref<Guests | null>(null);
const publicUrl = ref(true);
const ready = ref(false);
const at = `/api/together/${props.code}/guest`;
const fail = (e: unknown) => toast((e as Error).message, 6000);
const take = (r: Answer) => { guest.value = r.guest; publicUrl.value = r.publicUrl; ready.value = true; };

api<Answer>('GET', at).then(take).catch(() => { /* not in the room any more */ });
async function make(control?: boolean) { try { take(await api<Answer>('POST', at, control === undefined ? {} : { control })); } catch (e) { fail(e); } }
async function end() { try { await api('DELETE', at); guest.value = null; } catch (e) { fail(e); } }
async function copy() {
  if (!guest.value) return;
  try { await navigator.clipboard.writeText(guest.value.link); toast(t('Link copied')); } catch { toast(guest.value.link, 10000); }
}
</script>

<template>
  <div v-if="ready" class="room-guests">
    <h3>{{ t('Guests without an account') }}</h3>
    <template v-if="!guest">
      <p class="dim">{{ t('They open a link, type in a name and watch along in the browser. The link is only good for this room.') }}</p>
      <button @click="make()">{{ t('Invite guests') }}</button>
    </template>
    <template v-else>
      <div class="night-invite">
        <!-- An SVG the server made from the link. -->
        <div class="night-qr" v-html="guest.qr"></div>
        <div>
          <p class="night-link">{{ guest.link }}</p>
          <button class="small" @click="copy">{{ t('Copy link') }}</button>
          <button class="small" @click="end">{{ t('End') }}</button>
        </div>
      </div>
      <label class="chk"><input type="checkbox" :checked="guest.control" @change="make(($event.target as HTMLInputElement).checked)"> {{ t('Guests may also play, pause and jump') }}</label>
      <p v-if="!publicUrl" class="dim small">{{ t('No public address is set in the server settings, so the link has the address you use right now. From outside your home it only works if that address can be reached from there.') }}</p>
    </template>
  </div>
</template>
