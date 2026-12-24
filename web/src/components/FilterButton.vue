<script setup lang="ts">
// The "Filter" button of a library and its panel: the kinds of filter on the left (a state such as
// "Unwatched" switches at once), the values of the chosen kind on the right, with a search box.
// Emits set(filter, value); an empty value takes the filter off. With `advanced` (the number of advanced
// rules on), the panel ends with "Advanced filters…", which emits advanced.
// As in Plex, the panel opens with the kinds only; the values of a kind (every actor of a large library)
// are asked for when it is chosen.
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import { t } from '../i18n';
import { filterName, loadKinds, loadValues, MAIN, STATE, valueName, type Filter, type FilterValue } from '../filters';
import Icon from './Icon.vue';

const props = defineProps<{ url: string, active: Record<string, string>, rememberKey: string, advanced?: number }>();
const emit = defineEmits<{ set: [string, string], advanced: [] }>();
const open = ref(false);
// Not deeply reactive: a large library's list has tens of thousands of values, and only whole answers come in.
const filters = shallowRef<Filter[] | null>(null);
const error = ref('');
const cur = ref((() => { try { return localStorage.getItem(props.rememberKey) || ''; } catch { return ''; } })());
const needle = ref('');
const root = ref<HTMLElement | null>(null);
const LIMIT = 300;
const shift = ref(0); // px to the left, where the button is near the right edge

const n = computed(() => Object.keys(props.active).length + (props.advanced ? 1 : 0));
async function toggle() {
  open.value = !open.value;
  if (!open.value) return;
  const x = root.value ? root.value.getBoundingClientRect().left : 0;
  shift.value = innerWidth > 760 ? Math.min(0, Math.max(8 - x, innerWidth - 620 - x)) : 0;
  error.value = '';
  try { filters.value = await loadKinds(props.url); } catch (e) { error.value = (e as Error).message; }
}
// A new address (another kind in a show library, a collection) asks again. The kinds (and the values of the
// kind chosen last) are asked for soon after the page opens, so they are there when the panel is opened.
let early = 0;
watch(() => props.url, (u, old) => {
  if (old !== undefined) { filters.value = null; if (open.value) { open.value = false; toggle(); } }
  clearTimeout(early);
  early = window.setTimeout(() => {
    loadKinds(u).catch(() => { /* asked again on opening */ });
    loadValues(u, cur.value || 'genre').catch(() => { /* asked again on opening */ });
  }, 400);
}, { immediate: true });

const byName = computed(() => Object.fromEntries((filters.value || []).map(f => [f.filter, f])));
const groups = computed(() => {
  const all = filters.value || [];
  const states = STATE.map(k => byName.value[k]).filter(Boolean);
  const main = MAIN.map(k => byName.value[k]).filter(Boolean);
  return [states, main, all.filter(f => !states.includes(f) && !main.includes(f) && !f.advanced)].filter(g => g.length);
});
const chosen = computed<Filter | null>(() => {
  const f = byName.value[cur.value];
  if (f && f.type !== 'boolean') return f;
  return groups.value.flat().find(x => x.type !== 'boolean') || null;
});
// The values of the chosen kind, asked for when it is chosen (null while they come).
const values = shallowRef<FilterValue[] | null>(null);
const valuesError = ref('');
watch(() => open.value && chosen.value ? props.url + ' ' + chosen.value.filter : '', async key => {
  values.value = null; valuesError.value = '';
  if (!key || !chosen.value) return;
  const f = chosen.value;
  try {
    const v = await loadValues(props.url, f.filter);
    if (open.value && chosen.value?.filter === f.filter) values.value = v;
  } catch (e) { valuesError.value = (e as Error).message; }
});
const shown = computed(() => {
  const f = chosen.value; if (!f || !values.value) return { vals: [], more: 0 };
  const w = needle.value.trim().toLowerCase();
  const all = values.value.filter(x => !w || valueName(f.filter, x.value).toLowerCase().includes(w));
  return { vals: all.slice(0, LIMIT), more: Math.max(0, all.length - LIMIT) };
});
function pick(f: Filter) {
  if (f.type === 'boolean') { emit('set', f.filter, props.active[f.filter] ? '' : 'true'); return; }
  cur.value = f.filter; needle.value = '';
  try { localStorage.setItem(props.rememberKey, f.filter); } catch { /* none */ }
}
function choose(f: Filter, v: string) { emit('set', f.filter, props.active[f.filter] === v ? '' : v); }

// A click outside or Escape closes it.
const outside = (e: Event) => { if (open.value && root.value && !root.value.contains(e.target as Node)) open.value = false; };
const esc = (e: KeyboardEvent) => { if (open.value && e.key === 'Escape') { e.stopPropagation(); open.value = false; } };
document.addEventListener('pointerdown', outside, true);
document.addEventListener('keydown', esc, true);
onBeforeUnmount(() => { clearTimeout(early); document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', esc, true); });
</script>

<template>
  <div ref="root" class="fbtn-wrap">
    <button class="fbtn" :class="{ on: n }" aria-haspopup="true" :aria-expanded="open" @click="toggle">
      <Icon name="filter" /><span>{{ n ? t('Filter ({n})', { n }) : t('Filter') }}</span>
    </button>
    <div v-if="open" class="fpanel" :style="shift ? { left: shift + 'px' } : undefined" role="dialog" :aria-label="t('Filter')">
      <div class="fp-head"><b>{{ t('Filter') }}</b><button class="iconbtn" :aria-label="t('Close')" @click="open = false"><Icon name="close" /></button></div>
      <p v-if="error" class="err pad">{{ error }}</p>
      <div v-else-if="!filters" class="dim pad">{{ t('Loading…') }}</div>
      <template v-else>
        <div class="fp-left">
          <template v-for="(g, gi) in groups" :key="gi">
            <hr v-if="gi">
            <button v-for="f in g" :key="f.filter" class="fp-item" :class="{ cur: chosen && chosen.filter === f.filter, on: active[f.filter] }" @click="pick(f)">
              <span>{{ filterName(f.filter) }}</span>
              <small class="dim">{{ f.type === 'boolean' ? (active[f.filter] ? '✓' : f.count ?? '') : active[f.filter] ? valueName(f.filter, active[f.filter]).slice(0, 14) : '›' }}</small>
            </button>
          </template>
          <template v-if="advanced !== undefined">
            <hr>
            <button class="fp-item" :class="{ on: advanced }" @click="open = false; emit('advanced')"><span>{{ t('Advanced filters…') }}</span><small class="dim">{{ advanced || '' }}</small></button>
          </template>
        </div>
        <div class="fp-right">
          <template v-if="chosen">
            <input v-model="needle" type="search" class="full" :placeholder="t('Search {name}…', { name: filterName(chosen.filter) })">
            <p v-if="valuesError" class="err pad">{{ valuesError }}</p>
            <div v-else-if="!values" class="dim pad">{{ t('Loading…') }}</div>
            <div v-else class="fp-values">
              <button v-for="x in shown.vals" :key="x.value" class="fp-val" :class="{ on: active[chosen.filter] === x.value }" @click="choose(chosen, x.value)">
                <span>{{ valueName(chosen.filter, x.value) }}</span><small class="dim">{{ x.count }}</small>
              </button>
              <div v-if="!shown.vals.length" class="dim pad">{{ t('None found') }}</div>
              <div v-if="shown.more" class="dim pad">{{ t('{n} more — type to narrow down', { n: shown.more }) }}</div>
            </div>
          </template>
          <div v-else class="dim pad">{{ t('None found') }}</div>
        </div>
      </template>
    </div>
  </div>
</template>
