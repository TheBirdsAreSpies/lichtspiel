<script setup lang="ts">
// The "⋯" beside a library in the left menu (owner), as in the classic app: scan its files, its details again,
// analysis, emptying its trash, cleaning up its duplicates, who may see it, and the libraries page for its name, folders and removal. The menu is put
// on the page itself (the left menu scrolls and would cut it off).
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import { navList, setPinned } from '../nav';
import { useRouter } from 'vue-router';
import { api, get, list, session, type Section } from '../api';
import { activity, poke } from '../activity';
import { t } from '../i18n';
import { toast } from '../toast';
import AccessDialog from './AccessDialog.vue';
import Icon from './Icon.vue';
import Modal from './Modal.vue';

// section: a library (its tools, for the owner); navKey: an entry of the left menu (pin or unpin it, for everyone).
const props = defineProps<{ section?: Section, navKey?: string }>();
const admin = computed(() => !!session.me?.admin && !!props.section);
const navEntry = computed(() => navList.value.find(e => e.key === (props.navKey || (props.section ? 's' + props.section.id : ''))));
const router = useRouter();
const open = ref(false);
const at = ref({ left: 0, top: 0 });
const btn = ref<HTMLButtonElement | null>(null);
const menu = ref<HTMLElement | null>(null);
const access = ref(false);

const outside = (e: Event) => { if (!menu.value?.contains(e.target as Node) && !btn.value?.contains(e.target as Node)) close(); };
function close() { open.value = false; document.removeEventListener('pointerdown', outside, true); removeEventListener('resize', close); }
async function toggle() {
  if (open.value) return close();
  const r = btn.value!.getBoundingClientRect();
  at.value = { left: r.right + 6, top: r.top };
  open.value = true;
  document.addEventListener('pointerdown', outside, true); addEventListener('resize', close);
  // Kept on the screen: beside the button where there is room, else below it, and not past the bottom.
  await nextTick();
  const m = menu.value; if (!m) return;
  const w = m.offsetWidth, h = m.offsetHeight;
  let { left, top } = at.value;
  if (left + w > innerWidth - 8) { left = Math.max(8, r.right - w); top = r.bottom + 4; }
  if (top + h > innerHeight - 8) top = Math.max(8, innerHeight - h - 8);
  at.value = { left, top };
}
onBeforeUnmount(close);

async function reloadSections() {
  try { session.sections = list<Section>(await get('/library/sections'), 'Directory'); } catch { /* the menu shows the old counts */ }
}
async function run(what: () => Promise<void>) {
  close();
  try { await what(); } catch (e) { toast((e as Error).message, 6000); }
}
const s = () => props.section!;
const scan = () => run(async () => {
  await api('POST', `/library/sections/${s().id}/refresh`);
  toast(t('Scanning {name}', { name: s().title })); poke();
  setTimeout(reloadSections, 800);
});
const refreshAll = () => run(async () => {
  const r = await api<{ queued?: number }>('POST', `/library/sections/${s().id}/refreshMetadata`);
  toast(t('Downloading details for {n} movies and shows again — progress is shown at the top', { n: r.queued || 0 }), 5000); poke();
});
// "Detect … again" over the whole library (as on the libraries page): asked first, it can take days.
const redoing = ref<'credits' | 'intros' | null>(null);
const redoText = () => (redoing.value === 'credits'
  ? t('Look for the end credits of every video in “{name}” again, also of those already done? This can take a long time.', { name: s().title })
  : t('Listen to every season of “{name}” again, also those already done? This reads the whole sound of every episode and can take days.', { name: s().title }));
const redo = () => {
  const what = redoing.value; redoing.value = null;
  if (what) run(async () => {
    const r = await api<{ videos?: number, episodes?: number }>('POST', `/library/sections/${s().id}/${what}?all=1`);
    toast(what === 'credits' ? t('Checking {n} videos for credits — progress is shown at the top', { n: r.videos || 0 })
      : t('Listening to {n} episodes for intros — progress is shown at the top', { n: r.episodes || 0 }), 5000);
    poke();
  });
};
// "Empty trash": the count is asked for fresh (the left menu's may be old), then asked first, as on the libraries page.
const trash = ref(0);
const askTrash = () => run(async () => {
  const fresh = await get<{ trash?: number }>(`/library/sections/${s().id}`);
  if (fresh.trash) trash.value = fresh.trash;
  else toast(t('The trash of “{name}” is empty', { name: s().title }));
});
const emptyTrash = () => {
  trash.value = 0;
  run(async () => {
    const r = await api<{ removed: number }>('POST', `/library/sections/${s().id}/emptyTrash`);
    toast(t('{n} items taken out', { n: r.removed })); reloadSections();
    activity.finished++; // (the page beside the menu, home or a library, is read again: the titles are gone from it)
  });
};
const cleanUp = () => { close(); router.push({ path: '/duplicates', query: { section: String(s().id) } }); };
const analyze = (deep: boolean) => run(async () => {
  const r = await api<{ videos?: number }>('POST', `/library/sections/${s().id}/${deep ? 'deepanalyze' : 'analyze'}`);
  toast(t('Analyzing {n} videos — progress is shown at the top', { n: r.videos || 0 }), 5000); poke();
});
</script>

<template>
  <button ref="btn" type="button" class="nav-more" :class="{ open }" :title="t('More')" :aria-label="t('More')" aria-haspopup="menu" :aria-expanded="open" @click.prevent.stop="toggle"><Icon name="more" /></button>
  <Teleport to="body">
    <div v-if="open" ref="menu" class="menu side-menu" role="menu" :style="{ left: at.left + 'px', top: at.top + 'px' }">
      <template v-if="admin">
      <button class="menu-row" role="menuitem" @click="scan">{{ t('Scan library files') }}</button>
      <button class="menu-row" role="menuitem" @click="refreshAll">{{ t('Refresh all metadata') }}</button>
      <button class="menu-row" role="menuitem" @click="analyze(false)">{{ t('Analyze') }}</button>
      <button class="menu-row" role="menuitem" @click="analyze(true)">{{ t('Deep analysis') }}</button>
      <button class="menu-row" role="menuitem" @click="close(); redoing = 'credits'">{{ t('Detect credits again (all videos)') }}</button>
      <button v-if="section?.type === 'show'" class="menu-row" role="menuitem" @click="close(); redoing = 'intros'">{{ t('Detect intros again (all seasons)') }}</button>
      <button class="menu-row" role="menuitem" @click="askTrash">{{ t('Empty trash') }}</button>
      <button v-if="session.me?.can_clean_duplicates && section?.type !== 'artist'" class="menu-row" role="menuitem" @click="cleanUp">{{ t('Clean up duplicates') }}</button>
      <hr>
      <button class="menu-row" role="menuitem" @click="close(); access = true">{{ t('Grant access…') }}</button>
      <button class="menu-row" role="menuitem" @click="close(); router.push('/libraries')">{{ t('Manage library') }}</button>
      </template>
      <template v-if="navEntry">
        <hr v-if="admin">
        <button class="menu-row" role="menuitem" @click="close(); setPinned(navEntry.key, navEntry.hidden)">{{ navEntry.hidden ? t('Pin') : t('Unpin') }}</button>
      </template>
    </div>
  </Teleport>
  <AccessDialog v-if="access && section" :section="section.id" @close="access = false" />
  <Modal v-if="redoing && section" :title="redoing === 'credits' ? t('Detect credits again (all videos)') : t('Detect intros again (all seasons)')" @close="redoing = null">
    <p>{{ redoText() }}</p>
    <template #actions><button class="primary" @click="redo">{{ t('Start') }}</button><button @click="redoing = null">{{ t('Cancel') }}</button></template>
  </Modal>
  <Modal v-if="trash && section" :title="t('Empty trash')" @close="trash = 0">
    <p>{{ t('Take {n} unavailable items out of “{name}” for good? Their watched state and details go with them.', { n: trash, name: section.title }) }}</p>
    <template #actions><button class="danger" @click="emptyTrash">{{ t('Empty trash') }}</button><button @click="trash = 0">{{ t('Cancel') }}</button></template>
  </Modal>
</template>
