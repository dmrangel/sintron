<script setup lang="ts">
import Icon from "./Icon.vue";

defineProps<{ label: string; status?: string }>();
const q = defineModel<string>({ required: true });
</script>

<template>
  <div class="mb-3 flex items-center gap-3">
    <label class="flex w-full max-w-sm items-center gap-2 rounded-app border border-app-border bg-app-panel px-3 text-app-text-muted focus-within:border-app-accent">
      <Icon name="search" />
      <input v-model="q" type="search" spellcheck="false" :placeholder="label" :aria-label="label" class="w-full bg-transparent py-2 text-app-text-strong !outline-none" @keydown.esc="q = ''" />
    </label>
    <span class="text-sm text-app-text-muted" role="status">{{ status }}</span>
  </div>
</template>
