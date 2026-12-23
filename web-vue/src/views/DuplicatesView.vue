<script setup lang="ts">
// Duplicates (owner, GET /api/duplicates): the movies and episodes that are in a library more than once, their
// copies side by side (picture, sound, subtitles, size, who watched them), the best one marked. "Keep this one"
// deletes the other copies' files; their watched state, ratings and playlist places go to the one kept. "Keep
// them all" says they are no duplicates (a 3D and a normal cut …). ?section= for one library.
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { api, get, picture, session } from '../api';
import { fmtBytes, fmtDate, fmtDur, fmtNum, langName } from '../format';
import { t } from '../i18n';
import { audioName } from '../tracks';
import { toast } from '../toast';
import Modal from '../components/Modal.vue';

interface Copy {
  id: number, versionOf?: number | null, path: string, parts: number, size: number, bitrate: number, duration: number, container: string,
  videoCodec: string, resolution: string, bitDepth: number, hdr: string, audio: { language: string, codec: string, channels: number, atmos: boolean }[],
  subtitles: string[], addedAt: number, probed: boolean, watchedBy: number, playlists: number, sharedFile: boolean, best: boolean, edition?: string,
}
interface Group { id: number, type: string, title: string, episodeTitle?: string | null, season?: number | null, episode?: number | null, year?: number | null, sectionId: number, thumb: string, best: number, copies: Copy[] }

const route = useRoute();
const router = useRouter();
const section = computed(() => (typeof route.query.section === 'string' ? route.query.section : ''));
const libraries = computed(() => session.sections.filter(s => ['movie', 'show', 'other'].includes(s.type)));
const groups = ref<Group[] | null>(null);
const error = ref('');
async function load() {
  error.value = '';
  try { groups.value = (await get<{ groups: Group[] }>('/api/duplicates' + (section.value ? '?section=' + section.value : ''))).groups; }
  catch (e) { error.value = (e as Error).message; groups.value = []; }
}
watch(section, () => { groups.value = null; load(); }, { immediate: true });

const RES: Record<string, string> = { '4k': '4K', 1080: '1080p', 720: '720p', 480: '480p', sd: 'SD' };
const what = (g: Group) => (g.episode != null ? `${t('S{n}', { n: g.season || 0 })}${t('E{n}', { n: g.episode })}${g.episodeTitle ? ' · ' + g.episodeTitle : ''}` : g.year ? String(g.year) : '');
const picture1 = (c: Copy) => [RES[c.resolution] || c.resolution, c.hdr, c.bitDepth > 8 ? t('{n}-bit', { n: c.bitDepth }) : '', (c.videoCodec || '').toUpperCase()].filter(Boolean).join(' · ') || '–';
const sound = (c: Copy) => c.audio.map(a => audioName(a as never) + (a.atmos ? ' · Atmos' : ''));
const subs = (c: Copy) => c.subtitles.map(l => (l === '?' ? t('unknown') : langName(l) || l)).join(', ') || '–';
const sizeLine = (c: Copy) => [fmtBytes(c.size), c.bitrate ? t('{n} Mbit/s', { n: fmtNum(c.bitrate / 1000, 1) }) : ''].filter(Boolean).join(' · ');
const people = (c: Copy) => [c.watchedBy ? t('watched by {n}', { n: c.watchedBy }) : t('not watched'), c.playlists ? t('in {n} playlists', { n: c.playlists }) : ''].filter(Boolean).join(' · ');
const fileName = (p: string) => p.split(/[\\/]/).pop() || p;
const folder = (p: string) => p.slice(0, Math.max(0, p.length - fileName(p).length - 1));

// "Keep this one": asked first, with the files that go.
const asking = ref<{ g: Group, keep: Copy } | null>(null);
const busy = ref(false);
const others = (g: Group, keep: Copy) => g.copies.filter(c => c.id !== keep.id);
const blocked = (g: Group, keep: Copy) => others(g, keep).some(c => c.sharedFile);
async function keepOne() {
  const a = asking.value; if (!a) return;
  asking.value = null; busy.value = true;
  try {
    await api('POST', '/api/duplicates/resolve', { keep: a.keep.id, remove: others(a.g, a.keep).map(c => c.id) });
    toast(t('Kept one copy of “{title}”, deleted {n}', { title: a.g.title, n: others(a.g, a.keep).length }));
  } catch (e) { toast((e as Error).message, 6000); }
  busy.value = false;
  load();
}
async function keepAll(g: Group) {
  try { await api('POST', '/api/duplicates/keep', { ids: g.copies.map(c => c.id) }); toast(t('“{title}” is no longer shown here', { title: g.title })); }
  catch (e) { toast((e as Error).message, 6000); }
  load();
}
// "Keep the best everywhere": every group at once (those whose copies share a file with other episodes are left).
const bulk = ref(false);
const doable = computed(() => (groups.value || []).filter(g => !blocked(g, g.copies.find(c => c.best) || g.copies[0])));
const bulkFiles = computed(() => doable.value.reduce((n, g) => n + g.copies.length - 1, 0));
const progress = ref('');
async function keepBest() {
  bulk.value = false; busy.value = true;
  let done = 0, failed = 0;
  for (const g of doable.value) {
    const keep = g.copies.find(c => c.best) || g.copies[0];
    progress.value = t('Cleaning up {a} of {b}…', { a: done + failed + 1, b: doable.value.length });
    try { await api('POST', '/api/duplicates/resolve', { keep: keep.id, remove: others(g, keep).map(c => c.id) }); done++; } catch { failed++; }
  }
  progress.value = ''; busy.value = false;
  toast(failed ? t('{n} cleaned up, {m} could not be', { n: done, m: failed }) : t('{n} cleaned up', { n: done }), 6000);
  load();
}
const pickSection = (v: string) => router.replace({ query: v ? { section: v } : {} });
</script>

<template>
  <div>
    <h1>{{ t('Duplicates') }}</h1>
    <p class="dim">{{ t('Movies and episodes that are in a library more than once, their copies side by side. “Keep this one” deletes the other files; their watched state, ratings and playlist places go to the copy kept.') }}</p>
    <div class="bar-tools dup-tools">
      <select :value="section" :aria-label="t('Library')" @change="pickSection(($event.target as HTMLSelectElement).value)">
        <option value="">{{ t('All libraries') }}</option>
        <option v-for="s in libraries" :key="s.id" :value="String(s.id)">{{ s.title }}</option>
      </select>
      <button v-if="doable.length > 1" :disabled="busy" @click="bulk = true">{{ t('Keep the best everywhere') }}</button>
      <span v-if="progress" class="dim">{{ progress }}</span>
    </div>
    <p v-if="error" class="err">{{ error }}</p>
    <div v-if="!groups" class="skel line"></div>
    <p v-else-if="!groups.length && !error" class="empty">{{ t('No duplicates.') }}</p>
    <section v-for="g in groups || []" :key="g.id + ':' + g.copies.length" class="panel dup">
      <div class="dup-head">
        <img :src="picture(g.thumb, 120)" alt="" loading="lazy">
        <div>
          <h2><RouterLink :to="'/item/' + g.id">{{ g.title }}</RouterLink></h2>
          <div class="dim">{{ what(g) }}<template v-if="what(g)"> · </template>{{ t('{n} copies', { n: g.copies.length }) }}</div>
        </div>
        <button class="small" :disabled="busy" :title="t('They are no duplicates (another cut, 3D …): leave them as they are and no longer show them here')" @click="keepAll(g)">{{ t('Keep them all') }}</button>
      </div>
      <div class="table-wrap">
        <table class="table dup-table">
          <tbody>
            <tr><th></th><th v-for="(c, i) in g.copies" :key="c.id" :class="{ best: c.best }">{{ t('Copy {n}', { n: i + 1 }) }}<span v-if="c.best" class="dup-best">{{ t('Best') }}</span></th></tr>
            <tr><td class="dim">{{ t('Picture') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ picture1(c) }}<div v-if="!c.probed" class="dim">{{ t('not analyzed yet') }}</div></td></tr>
            <tr><td class="dim">{{ t('Sound') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }"><div v-for="(a, i) in sound(c)" :key="i">{{ a }}</div><template v-if="!c.audio.length">–</template></td></tr>
            <tr><td class="dim">{{ t('Subtitles') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ subs(c) }}</td></tr>
            <tr><td class="dim">{{ t('Size') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ sizeLine(c) }}</td></tr>
            <tr><td class="dim">{{ t('Length') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ fmtDur(c.duration) || '–' }}</td></tr>
            <tr><td class="dim">{{ t('File') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }" class="dup-file" :title="c.path">{{ fileName(c.path) }}<div class="dim">{{ (c.container || '').toUpperCase() }}<template v-if="c.parts > 1"> · {{ t('{n} parts', { n: c.parts }) }}</template><template v-if="c.versionOf"> · {{ t('merged version') }}</template></div></td></tr>
            <tr><td class="dim">{{ t('Folder') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }" class="dup-file">{{ folder(c.path) || '–' }}</td></tr>
            <tr><td class="dim">{{ t('Added') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ fmtDate(c.addedAt) }}</td></tr>
            <tr><td class="dim">{{ t('Watched') }}</td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">{{ people(c) }}</td></tr>
            <tr><td></td><td v-for="c in g.copies" :key="c.id" :class="{ best: c.best }">
              <button :class="c.best ? 'primary' : ''" :disabled="busy || blocked(g, c)" :title="blocked(g, c) ? t('Another copy shares its file with other episodes; delete it from its own page') : ''" @click="asking = { g, keep: c }">{{ t('Keep this one') }}</button>
            </td></tr>
          </tbody>
        </table>
      </div>
    </section>
    <Modal v-if="asking" :title="t('Keep this copy and delete the others?')" @close="asking = null">
      <p>{{ t('These files are deleted from disk. Watched state, ratings and playlist places go to the copy kept.') }}</p>
      <ul class="dup-list"><li v-for="c in others(asking.g, asking.keep)" :key="c.id"><code>{{ c.path }}</code></li></ul>
      <template #actions><button class="danger" @click="keepOne">{{ t('Delete {n}', { n: others(asking.g, asking.keep).length }) }}</button><button @click="asking = null">{{ t('Cancel') }}</button></template>
    </Modal>
    <Modal v-if="bulk" :title="t('Keep the best everywhere')" @close="bulk = false">
      <p>{{ t('In {g} titles the best copy is kept and {n} files are deleted from disk. Watched state, ratings and playlist places go to the copies kept.', { g: doable.length, n: bulkFiles }) }}</p>
      <template #actions><button class="danger" @click="keepBest">{{ t('Delete {n}', { n: bulkFiles }) }}</button><button @click="bulk = false">{{ t('Cancel') }}</button></template>
    </Modal>
  </div>
</template>
