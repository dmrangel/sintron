<script setup lang="ts">
import { reactive } from "vue";
import CardGrid from "../components/CardGrid.vue";
import TrackList from "../components/TrackList.vue";
import Icon from "../components/Icon.vue";
import { attempt, cached, lib, type Item } from "../library";
import { api, DJ_URI } from "../player";

const s = reactive({ recent: [] as Item[], tracks: [] as Item[], artists: [] as Item[], loading: true, error: "" });

// Cada bloco falha sozinho: sem permissão para um, os outros aparecem.
async function load() {
  const set = (k: "recent" | "tracks" | "artists", p: Promise<{ items: Item[] }>) =>
    p.then((r) => (s[k] = r.items)).catch((e) => (s.error = String(e)));
  await Promise.all([
    set("recent", cached("home:recent", lib.recent, 60_000)),
    set("tracks", cached("home:tracks", () => lib.top("tracks"), 3_600_000)),
    set("artists", cached("home:artists", () => lib.top("artists"), 3_600_000)),
  ]);
  s.loading = false;
}
load();
const startDj = () => attempt(() => api.playUri(DJ_URI), "Chamando o DJ");
</script>

<template>
  <button class="mb-6 flex items-center gap-2 rounded-app bg-app-card px-4 py-2 font-semibold text-app-text-strong hover:bg-app-card-raised" title="Tocar o DJ do Spotify no Sintron" @click="startDj">
    <Icon name="dj" class="text-app-accent" /> DJ do Spotify
  </button>
  <p v-if="s.loading" class="text-sm text-app-text-muted">Carregando…</p>
  <p v-if="s.error" class="mb-4 text-sm text-app-danger">{{ s.error }}</p>
  <section v-if="s.artists.length" class="mb-8">
    <h2 class="mb-3 text-lg font-bold text-app-text-strong">Seus artistas do mês</h2>
    <CardGrid :items="s.artists.slice(0, 6)" />
  </section>
  <div class="grid gap-8 xl:grid-cols-2">
    <section v-if="s.recent.length">
      <h2 class="mb-2 text-lg font-bold text-app-text-strong">Tocadas recentemente</h2>
      <TrackList :items="s.recent.slice(0, 15)" hide-album />
    </section>
    <section v-if="s.tracks.length">
      <h2 class="mb-2 text-lg font-bold text-app-text-strong">Suas mais ouvidas do mês</h2>
      <TrackList :items="s.tracks.slice(0, 15)" hide-album />
    </section>
  </div>
</template>
