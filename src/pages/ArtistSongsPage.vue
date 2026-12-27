<script setup lang="ts">
// Todas as músicas do artista: o Spotify não tem essa lista, então ela vem da discografia, lançamento a lançamento.
import { computed, reactive, toRefs } from "vue";
import FilterInput from "../components/FilterInput.vue";
import Icon from "../components/Icon.vue";
import LoadMore from "../components/LoadMore.vue";
import TrackList from "../components/TrackList.vue";
import { artistSongs, attempt, lib, unique, useFilter, usePaged } from "../library";
import { setSource } from "../queue";

const props = defineProps<{ id: string; artist: string }>();
// Cada página gasta ~11 da cota do Spotify (ele conta álbum por álbum): vale até fechar o app.
const { s, more, fill } = usePaged(`artist-songs:${props.id}`, (o) => artistSongs(props.id, o), Infinity);
// O single costuma repetir a faixa do álbum.
const view = reactive({ ...toRefs(s), items: computed(() => unique(s.items)) });
const { q, active, items } = useFilter(view, more);

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
const status = computed(() => {
  const n = active.value ? count(items.value.length, "encontrada", "encontradas") : count(view.items.length, "música", "músicas");
  return s.next === null || s.error ? n : active.value ? `${n} · procurando…` : `${n} até aqui`;
});

function playAll() {
  attempt(async () => {
    await fill();
    const uris = view.items.filter((t) => t.playable).map((t) => t.uri);
    await lib.playTracks(uris.slice(0, 100));
    setSource(uris, view.items);
  });
}
</script>

<template>
  <header class="mb-6">
    <h1 class="mb-1 text-3xl font-bold text-app-text-strong">{{ artist }}</h1>
    <p class="mb-4 text-sm text-app-text-muted">Todas as músicas: álbuns, singles e participações</p>
    <button
      class="flex items-center gap-2 rounded-app bg-app-accent px-5 py-2 font-semibold text-app-on-accent disabled:opacity-50"
      :disabled="!view.items.length"
      @click="playAll"
    >
      <Icon name="play" /> Tocar
    </button>
  </header>
  <FilterInput v-model="q" label="Buscar neste artista" :status="status" />
  <TrackList :items="items" :all="view.items" :fill="fill" />
  <LoadMore v-if="!active || s.error" :state="s" @more="more" />
</template>
