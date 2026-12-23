<script setup lang="ts">
import { ref } from "vue";
import { attempt } from "../library";
import { api, player } from "../player";
import { setTheme, theme, THEMES } from "../theme";

const emit = defineEmits<{ logout: [] }>();
const uri = ref("");
async function playUri() {
  if (await attempt(() => api.playUri(uri.value), "Tocando")) uri.value = "";
}
</script>

<template>
  <h1 class="mb-4 text-2xl font-bold text-app-text-strong">Configurações</h1>

  <section class="mb-4 rounded-app-lg bg-app-card p-5">
    <h2 class="mb-3 font-semibold text-app-text-strong">Tema</h2>
    <div class="flex gap-3">
      <!-- A classe do tema no próprio botão faz a miniatura usar as cores daquele tema. -->
      <button
        v-for="t in THEMES"
        :key="t.id"
        class="w-36 rounded-app border-2 p-2 text-left"
        :class="theme === t.id ? 'border-app-accent' : 'border-app-border'"
        :aria-pressed="theme === t.id"
        @click="setTheme(t.id)"
      >
        <span :class="`theme-${t.id}`" class="preview mb-2 flex h-16 overflow-hidden rounded-app-sm">
          <span class="side w-1/4" /><span class="flex flex-1 flex-col justify-end p-1.5"><span class="bar mb-1 h-2 w-2/3 rounded" /><span class="dot h-3 w-3 rounded-full" /></span>
        </span>
        <span class="font-medium text-app-text-strong">{{ t.label }}</span>
      </button>
    </div>
  </section>

  <section class="mb-4 rounded-app-lg bg-app-card p-5">
    <h2 class="mb-3 font-semibold text-app-text-strong">Tocar um link do Spotify</h2>
    <form class="flex gap-2" @submit.prevent="playUri">
      <input
        v-model="uri"
        placeholder="https://open.spotify.com/track/…"
        class="flex-1 rounded-app border border-app-border bg-app-panel px-3 py-2 text-app-text-strong outline-none focus:border-app-accent"
      />
      <button class="rounded-app bg-app-accent px-4 py-2 font-semibold text-app-on-accent disabled:opacity-50" :disabled="!uri.trim()">Tocar</button>
    </form>
  </section>

  <section class="mb-4 rounded-app-lg bg-app-card p-5">
    <h2 class="mb-3 font-semibold text-app-text-strong">Conta</h2>
    <button class="rounded-app bg-app-card-raised px-4 py-2 text-app-text-strong" @click="emit('logout')">Sair da conta</button>
  </section>

  <details class="rounded-app-lg bg-app-card p-5 text-sm">
    <summary class="font-semibold text-app-text-strong">Log do player</summary>
    <pre class="mt-3 max-h-60 overflow-y-auto rounded-app bg-app-panel p-3 text-xs text-app-text-muted select-text">{{ player.logs.join("\n") }}</pre>
  </details>
</template>

<style scoped>
.preview {
  background: var(--surface-1);
}
.side {
  background: var(--surface-2);
}
.bar {
  background: var(--surface-4);
}
.dot {
  background: var(--color-brand);
}
</style>
