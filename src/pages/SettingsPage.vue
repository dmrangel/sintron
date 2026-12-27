<script setup lang="ts">
import { ref } from "vue";
import { adaptive } from "../adaptive";
import DesktopSettings from "../components/DesktopSettings.vue";
import PlayerLog from "../components/PlayerLog.vue";
import { attempt } from "../library";
import { api, player } from "../player";
import { setSource } from "../queue";
import { setTheme, theme, THEMES } from "../theme";
import { shown } from "../visualizer";

const uri = ref("");
async function playUri() {
  if (!(await attempt(() => api.playUri(uri.value), player.state?.external ? "Aberto no Spotify" : "Tocando"))) return;
  uri.value = "";
  setSource([]);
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
    <label class="mt-3 flex items-start gap-3 py-1.5">
      <input v-model="adaptive" type="checkbox" class="mt-1 accent-app-accent" />
      <span>
        <span class="block text-app-text-strong">Tema adaptativo</span>
        <span class="block text-sm text-app-text-muted">O aplicativo e o visualizador usam as cores da capa da música.</span>
      </span>
    </label>
    <label class="flex items-start gap-3 py-1.5">
      <input v-model="shown" type="checkbox" class="mt-1 accent-app-accent" />
      <span>
        <span class="block text-app-text-strong">Visualizador</span>
        <span class="block text-sm text-app-text-muted">Janelinha no canto inferior esquerdo. Desligado, não usa processador.</span>
      </span>
    </label>
  </section>

  <DesktopSettings />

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

  <PlayerLog v-if="!player.state?.external" class="mb-4" />

  <section class="flex items-center gap-4 rounded-app-lg bg-app-card p-5">
    <div class="flex-1">
      <h2 class="font-semibold text-app-text-strong">Registro de problemas</h2>
      <p class="text-sm text-app-text-muted">
        Travamentos, erros e uso de memória ficam em um arquivo no seu computador, sem senhas nem o que você ouve. Se algo der errado, envie o
        <b>sintron.log</b>.
      </p>
    </div>
    <button class="rounded-app bg-app-card-raised px-4 py-2 font-semibold text-app-text-strong" @click="attempt(api.openLog)">Abrir a pasta</button>
  </section>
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
