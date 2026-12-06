<script setup lang="ts">
// Which version of a title plays (4K, 1080p …), asked when it is started from a poster (see versions.ts).
import { t } from '../i18n';
import { answerVersion, versionAsk, versionName } from '../versions';
import Modal from './Modal.vue';
</script>

<template>
  <Modal v-if="versionAsk.item" :title="t('Which version?')" @close="answerVersion(null)">
    <div class="versions">
      <button v-for="(m, i) in versionAsk.item.Media || []" :key="i" type="button" class="full" @click="answerVersion(i)">
        {{ versionName(m) || t('Version {n}', { n: i + 1 }) }}
      </button>
    </div>
    <template #actions>
      <button type="button" @click="answerVersion(null)">{{ t('Cancel') }}</button>
    </template>
  </Modal>
</template>

<style scoped>
.versions { display: flex; flex-direction: column; gap: 8px; }
</style>
