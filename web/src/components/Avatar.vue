<script setup lang="ts">
// A profile picture: the person's own picture, their emoji, or the first letter of their name.
defineProps<{ name: string, avatar?: string, url?: string | null, big?: boolean }>();
</script>

<template>
  <span class="av" :class="{ big, pic: !!url, emoji: !url && !!avatar }">
    <img v-if="url" :src="url" alt="">
    <template v-else-if="avatar">{{ avatar }}</template>
    <template v-else>{{ (name[0] || '?').toUpperCase() }}</template>
  </span>
</template>
