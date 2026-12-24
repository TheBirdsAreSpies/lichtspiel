<script setup lang="ts">
// A row of posters that scrolls sideways, with arrow buttons for a mouse. Other cards go into its default slot.
import { computed, onBeforeUpdate, onUpdated, ref } from 'vue';
import type { Item } from '../api';
import { t } from '../i18n';
import { rowMotion } from '../motion';
import { loadWhenNear } from '../near';
import Icon from './Icon.vue';
import PosterCard from './PosterCard.vue';

// cont: the Continue Watching row (a title can be taken off it, from its menu).
// picked: the ids selected on the page (home); with it the posters have the circle that selects them.
const props = defineProps<{ title: string, items: Item[], wide?: boolean, cont?: boolean, picked?: Set<number> }>();
// changed: a poster's menu changed its title (watched, unwatched …); the page may read its rows again.
const emit = defineEmits<{ changed: [id: number], pick: [id: number, e: MouseEvent] }>();
const gone = ref(new Set<number>());
const shown = computed(() => props.items.filter(i => !gone.value.has(i.id)));
const strip = ref<HTMLElement | null>(null);
loadWhenNear(strip);
// A title that comes in or goes: the others slide to make room.
const motion = rowMotion();
onBeforeUpdate(() => { if (strip.value) motion.before(strip.value); });
onUpdated(() => { if (strip.value) motion.after(strip.value); });
const page = (dir: number) => { const el = strip.value; if (el) el.scrollBy({ left: dir * el.clientWidth * 0.8, behavior: 'smooth' }); };
</script>

<template>
  <section v-if="shown.length || $slots.default" class="row lane">
    <div class="row-head">
      <h2>{{ title }}<slot name="head" /></h2>
      <span class="row-arrows">
        <button class="iconbtn" :aria-label="t('Back')" @click="page(-1)"><Icon name="left" /></button>
        <button class="iconbtn" :aria-label="t('Next')" @click="page(1)"><Icon name="right" /></button>
      </span>
    </div>
    <div ref="strip" class="strip" :class="{ picking: !!picked?.size }">
      <slot><PosterCard v-for="it in shown" :key="it.id" :item="it" :wide="wide" :cont="cont" :pickable="!!picked" :picked="picked?.has(it.id)" :picking="!!picked?.size" @pick="emit('pick', it.id, $event)" @removed="gone = new Set([...gone, $event])" @changed="emit('changed', $event)" /></slot>
    </div>
  </section>
</template>
