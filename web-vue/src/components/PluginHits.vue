<script setup lang="ts">
// The plugins a search in the settings found (owner): whether each is on, and where it is set up and shown.
import { t } from '../i18n';
import type { Installed } from '../plugins';

defineProps<{ plugins: Installed[] }>();
const emit = defineEmits<{ go: [] }>();
</script>

<template>
  <template v-if="plugins.length">
    <h2>{{ t('Plugins') }}</h2>
    <div class="list">
      <div v-for="p in plugins" :key="p.id" class="li hit">
        <div class="grow">
          <b>{{ p.name }}</b> <span :class="p.enabled ? 'ok' : 'dim'">{{ p.enabled ? t('on') : t('off') }}</span>
          <div v-if="p.description" class="dim">{{ p.description }}</div>
        </div>
        <RouterLink class="btn small" to="/plugins">{{ t('Plugin settings') }}</RouterLink>
        <RouterLink v-if="p.enabled && p.user_panel && p.placement !== 'settings'" class="btn small" :to="'/plugin/' + p.id">{{ t('Open its page') }}</RouterLink>
        <RouterLink v-if="p.enabled && p.user_panel && p.placement !== 'sidebar'" class="btn small" to="/settings/account" @click="emit('go')">{{ t('Settings → Account') }}</RouterLink>
      </div>
    </div>
  </template>
</template>

<style scoped>
.hit { flex-wrap: wrap; }
.hit .grow { min-width: 220px; }
</style>
