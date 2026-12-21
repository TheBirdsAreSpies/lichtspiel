<script setup lang="ts">
// Choosing a profile picture: an emoji, a picture of one's own (at most 2 MB), or none (the initial).
// `path` is where it goes: /api/me/avatar, or /api/users/{id}/avatar for an admin.
import { ref } from 'vue';
import { api } from '../api';
import { t } from '../i18n';
import { toast } from '../toast';
import Modal from './Modal.vue';

const props = defineProps<{ path: string, name: string }>();
const emit = defineEmits<{ close: [], saved: [v: { avatar: string, avatar_url: string | null }] }>();
const EMOJI = ['🦊', '🐻', '🐼', '🐨', '🐯', '🦁', '🐸', '🐵', '🐧', '🐢', '🦄', '🐙', '🦖', '🐝', '🐱', '🐶', '🌟', '🚀', '⚽', '🎸', '🍕', '🌈', '👻', '🤖'];
const busy = ref(false);

async function send(body: Record<string, unknown>) {
  busy.value = true;
  try {
    emit('saved', await api<{ avatar: string, avatar_url: string | null }>('PUT', props.path, body));
    emit('close');
  } catch (e) { toast((e as Error).message, 5000); }
  busy.value = false;
}
function file(e: Event) {
  const f = (e.target as HTMLInputElement).files?.[0];
  if (!f) return;
  if (f.size > 2 * 1024 * 1024) { toast(t('The picture is larger than 2 MB'), 5000); return; }
  const r = new FileReader();
  r.onload = () => send({ data: String(r.result) });
  r.readAsDataURL(f);
}
</script>

<template>
  <Modal :title="t('Profile picture for {name}', { name })" @close="emit('close')">
    <div class="emoji-grid">
      <button v-for="e in EMOJI" :key="e" type="button" :disabled="busy" @click="send({ emoji: e })">{{ e }}</button>
    </div>
    <label class="btn">{{ t('Choose a picture…') }}<input type="file" accept="image/jpeg,image/png,image/webp,image/gif" hidden @change="file"></label>
    <template #actions>
      <button :disabled="busy" @click="send({ remove: true })">{{ t('No picture') }}</button>
      <button @click="emit('close')">{{ t('Cancel') }}</button>
    </template>
  </Modal>
</template>
