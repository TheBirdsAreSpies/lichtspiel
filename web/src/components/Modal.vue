<script lang="ts">
// The boxes open now, the top one last: Escape closes only that one.
const open: symbol[] = [];
</script>

<script setup lang="ts">
// A box over the page: a title, what goes in it, and buttons at the bottom (slot "actions").
// Escape, a click beside it and the ✕ at the top right close it.
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { t } from '../i18n';
import Icon from './Icon.vue';

defineProps<{ title: string, wide?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const box = ref<HTMLElement | null>(null);
const me = Symbol('modal');
const esc = (e: KeyboardEvent) => { if (e.key === 'Escape' && open[open.length - 1] === me) { e.stopPropagation(); emit('close'); } };
onMounted(() => {
  open.push(me);
  document.addEventListener('keydown', esc, true);
  // The first field to type in or pick from gets the focus, else the box itself (so Tab stays in it). Not a
  // checkbox: its focus ring looked like a mistake in a box opened with the mouse.
  const first = box.value && box.value.querySelector<HTMLElement>('input:not([type=checkbox]):not([type=radio]), select, textarea');
  (first || box.value)?.focus();
});
onBeforeUnmount(() => { document.removeEventListener('keydown', esc, true); open.splice(open.indexOf(me), 1); });
</script>

<template>
  <Teleport to="body">
    <div class="modal-back" @mousedown.self="emit('close')">
      <div ref="box" class="modal" :class="{ wide }" role="dialog" aria-modal="true" :aria-label="title" tabindex="-1">
        <div class="modal-head"><h2>{{ title }}</h2><button type="button" class="iconbtn modal-x" :title="t('Close')" :aria-label="t('Close')" @click="emit('close')"><Icon name="close" /></button></div>
        <slot />
        <div class="actions"><slot name="actions" /></div>
      </div>
    </div>
  </Teleport>
</template>
