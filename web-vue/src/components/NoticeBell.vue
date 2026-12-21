<script setup lang="ts">
// The bell at the top (with the owner's "Notifications" on): new episodes of shows you watch, downloads that
// are ready, wishes that arrived and what plugins report. Asked for every minute; opening it lists them, a
// click goes to the title (and marks it read).
import { onUnmounted, reactive, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { api, get, picture, session, type Item } from '../api';
import { fmtAgo } from '../format';
import { t } from '../i18n';
import Icon from './Icon.vue';
import Modal from './Modal.vue';

export interface Notice { id: number, kind: string, at: number, read: boolean, count: number, detail: string, text: string, latest: string | null, item: Item | null }

const router = useRouter();
const bell = reactive({ unread: 0, list: [] as Notice[] });
const open = ref(false);
let timer = 0;
// Bumped by each change made here: an answer asked for before it is out of date.
let changes = 0;

async function load() {
  if (!session.me || !session.me.notifications) return;
  const at = changes;
  try {
    const r = await get<{ unread: number, notifications: Notice[] }>('/api/notifications');
    if (at !== changes) return;
    bell.unread = r.unread; bell.list = r.notifications;
  } catch { /* the server away for a moment: asked again in a minute */ }
}
watch(() => session.me && session.me.id && session.me.notifications, on => {
  clearInterval(timer);
  if (on) { load(); timer = window.setInterval(load, 60000); }
}, { immediate: true });
onUnmounted(() => clearInterval(timer));

function headline(n: Notice): string {
  const title = (n.item && n.item.title) || '';
  if (n.kind === 'episode') return n.count > 1 ? t('{n} new episodes of {show}', { n: n.count, show: title }) : t('New episode of {show}', { show: title });
  if (n.kind === 'download') return t('Your download is ready');
  if (n.kind === 'wish') return t('Your wish is here');
  return n.text;
}
function line(n: Notice): string {
  if (n.kind === 'episode') return n.detail;
  if (n.kind === 'download' || n.kind === 'wish') return (n.item && n.item.title) || '';
  return n.kind === 'plugin' && n.item ? n.item.title : '';
}
async function go(n: Notice) {
  open.value = false;
  changes++;
  if (!n.read) { n.read = true; bell.unread = Math.max(0, bell.unread - 1); api('POST', '/api/notifications/read', { id: n.id }).catch(() => {}); }
  if (n.kind === 'download') router.push('/downloads');
  else if (n.kind === 'episode' && n.count === 1 && n.latest) router.push('/item/' + n.latest);
  else if (n.item) router.push('/item/' + n.item.ratingKey);
}
async function allRead() {
  changes++;
  bell.list.forEach(n => { n.read = true; }); bell.unread = 0;
  await api('POST', '/api/notifications/read', {}).catch(() => {});
}
async function clear() {
  changes++;
  bell.list = []; bell.unread = 0; open.value = false;
  await api('DELETE', '/api/notifications').catch(() => {});
}
function show() { open.value = true; load(); }
</script>

<template>
  <button v-if="session.me && session.me.notifications" type="button" class="themebtn bellbtn" :class="{ on: bell.unread > 0 }"
    :title="bell.unread ? t('{n} new notifications', { n: bell.unread }) : t('Notifications')" :aria-label="t('Notifications')" @click="show">
    <Icon name="bell" /><b v-if="bell.unread">{{ bell.unread > 9 ? '9+' : bell.unread }}</b>
  </button>
  <Modal v-if="open" :title="t('Notifications')" wide @close="open = false">
    <p v-if="!bell.list.length" class="dim">{{ t('Nothing new. New episodes of shows you watch or have on your watchlist, downloads that are ready and wishes that arrived show up here.') }}</p>
    <div v-else class="list qlist bell-list">
      <button v-for="n in bell.list" :key="n.id" type="button" class="li" :class="{ unread: !n.read }" @click="go(n)">
        <img v-if="n.item && n.item.thumb" :src="picture(n.item.thumb, 160)" loading="lazy" alt="">
        <div class="grow">
          <b>{{ headline(n) }}</b>
          <div v-if="line(n)" class="dim">{{ line(n) }}</div>
          <div class="dim small-note">{{ fmtAgo(n.at, Date.now() / 1000) }}</div>
        </div>
      </button>
    </div>
    <template #actions>
      <button v-if="bell.unread" class="primary" @click="allRead">{{ t('Mark all as read') }}</button>
      <button v-if="bell.list.length" @click="clear">{{ t('Clear all') }}</button>
      <button @click="open = false">{{ t('Close') }}</button>
    </template>
  </Modal>
</template>
