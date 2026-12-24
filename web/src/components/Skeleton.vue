<script setup lang="ts">
// What stands in for a list or cards while they load: shapes about as large as what comes, shown only when it takes
// a moment (the delay is in .skel).
withDefaults(defineProps<{ kind?: 'rows' | 'cards', n?: number }>(), { kind: 'rows', n: 4 });
</script>

<template>
  <div class="skels" :class="kind" aria-hidden="true"><div v-for="i in n" :key="i" class="skel"></div></div>
</template>
