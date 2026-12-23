<script setup lang="ts">
import { reactive, watch } from "vue";
import TrackList from "../components/TrackList.vue";
import { lib, type Item } from "../library";
import { player } from "../player";

const s = reactive({ current: null as Item | null, next: [] as Item[], loading: true, error: "" });
async function load() {
  try {
    Object.assign(s, await lib.queue(), { error: "" });
  } catch (e) {
    s.error = String(e);
  } finally {
    s.loading = false;
  }
}
load();
// Trocou de faixa: a fila andou. O Spotify leva um instante para atualizar.
let timer = 0;
watch(
  () => player.state?.track?.uri,
  () => {
    clearTimeout(timer);
    timer = window.setTimeout(load, 1200);
  },
);
</script>

<template>
  <div class="mb-4 flex items-center">
    <h1 class="text-2xl font-bold text-app-text-strong">Fila</h1>
    <button class="ml-auto rounded-app bg-app-card-raised px-3 py-1 text-sm text-app-text-strong" @click="load">Atualizar</button>
  </div>
  <p v-if="s.error" class="text-sm text-app-danger">{{ s.error }}</p>
  <p v-else-if="s.loading" class="text-sm text-app-text-muted">Carregando…</p>
  <template v-else>
    <template v-if="s.current">
      <h2 class="mb-2 font-semibold text-app-text-muted">Tocando agora</h2>
      <TrackList :items="[s.current]" />
    </template>
    <h2 class="mt-6 mb-2 font-semibold text-app-text-muted">A seguir</h2>
    <TrackList :items="s.next" />
    <p v-if="!s.next.length" class="text-sm text-app-text-muted">A fila está vazia.</p>
  </template>
</template>
