<script setup lang="ts">
// The calendar: what comes in the next 90 days, day by day (see coming.ts).
import { computed, onMounted, ref } from 'vue';
import { api, picture } from '../api';
import { comingDay, comingWhat, loadComing, type Coming } from '../coming';
import { lang, t } from '../i18n';
import { toast } from '../toast';
import Skeleton from '../components/Skeleton.vue';

const DAYS = 90;
const entries = ref<Coming[] | null>(null);
const error = ref('');
onMounted(async () => {
  try { entries.value = (await loadComing(DAYS)).entries; } catch (e) { error.value = (e as Error).message; }
});
const days = computed(() => {
  const m = new Map<string, Coming[]>();
  for (const e of entries.value || []) { if (!m.has(e.date)) m.set(e.date, []); m.get(e.date)!.push(e); }
  return [...m];
});
const pic = (e: Coming) => (e.thumb ? picture(e.thumb, 100) : e.poster || '');
// A coming movie wished for here, through the wish list plugin (as "Wish for it" on its own page); every
// date of the same movie shows it as wished.
const wishing = ref('');
const wishKey = (e: Coming) => (e.wish ? `${e.source}:${e.wish.kind}:${e.wish.id}` : '');
async function wish(e: Coming) {
  if (!e.wish || wishing.value) return;
  const key = wishKey(e);
  wishing.value = key;
  try {
    const r = await api<{ message?: string, error?: string }>('POST', `/api/plugins/${encodeURIComponent(e.source || '')}/call/wish`, { lang: lang.value, args: e.wish });
    if (r.error) toast(r.error, 6000);
    else {
      for (const x of entries.value || []) if (wishKey(x) === key) x.wished = true;
      if (r.message) toast(r.message, 5000);
    }
  } catch (err) { toast((err as Error).message, 6000); } finally { wishing.value = ''; }
}
</script>

<template>
  <div>
    <h1>{{ t('Calendar') }}</h1>
    <p class="dim">{{ t('New episodes of the shows in your libraries, looked up once a day. With the wish list plugin on, coming movies and shows too, to be wished for right here.') }}</p>
    <p v-if="error" class="err">{{ error }}</p>
    <Skeleton v-else-if="entries === null" :n="6" />
    <p v-else-if="!entries.length" class="empty">{{ t('Nothing is coming in the next {n} days.', { n: DAYS }) }}</p>
    <template v-for="[date, list] in days" :key="date">
      <h2>{{ comingDay(date, true) }}</h2>
      <div class="pp-items">
        <div v-for="(e, i) in list" :key="i" class="pp-item">
          <img v-if="pic(e)" :src="pic(e)" alt="" loading="lazy" referrerpolicy="no-referrer">
          <div v-else class="pp-noimg"></div>
          <div class="grow">
            <RouterLink v-if="e.show_id" :to="'/item/' + e.show_id"><b>{{ e.title }}</b></RouterLink><b v-else>{{ e.title }}</b>
            <div class="dim">{{ comingWhat(e) }}</div>
          </div>
          <template v-if="e.wish">
            <span v-if="e.wished" class="dim small">✓ {{ t('Wished') }}</span>
            <button v-else class="small" :disabled="wishing === wishKey(e)" @click="wish(e)">{{ t('Wish for it') }}</button>
          </template>
        </div>
      </div>
    </template>
  </div>
</template>
