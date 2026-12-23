<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
import CardGrid from "../components/CardGrid.vue";
import TrackList from "../components/TrackList.vue";
import { attempt, cached, lib, type SearchKind, type SearchResult } from "../library";
import { search as saved } from "./searchState";

const KINDS: { id: SearchKind; key: keyof SearchResult; label: string }[] = [
  { id: "track", key: "tracks", label: "Músicas" },
  { id: "artist", key: "artists", label: "Artistas" },
  { id: "album", key: "albums", label: "Álbuns" },
  { id: "playlist", key: "playlists", label: "Playlists" },
];
const input = ref<HTMLInputElement>();
const state = reactive({ loading: false, more: false, error: "" });
onMounted(() => input.value?.focus());

// Espera parar de digitar e descarta respostas atrasadas de buscas antigas.
let timer = 0;
let seq = 0;
watch(
  () => saved.q,
  (q) => {
    clearTimeout(timer);
    seq++;
    state.error = "";
    if (!q.trim()) {
      saved.result = null;
      state.loading = false;
      return;
    }
    timer = window.setTimeout(() => run(q.trim()), 450);
  },
);
async function run(q: string) {
  const mine = ++seq;
  state.loading = true;
  try {
    const r = await cached(`search:${q}`, () => lib.search(q, KINDS.map((k) => k.id).join(",")));
    if (mine === seq) saved.result = JSON.parse(JSON.stringify(r));
  } catch (e) {
    if (mine === seq) state.error = String(e);
  } finally {
    if (mine === seq) state.loading = false;
  }
}

const tab = computed(() => KINDS.find((k) => k.id === saved.tab)!);
const page = computed(() => saved.result?.[tab.value.key] ?? null);

async function more() {
  const p = page.value;
  if (!p || p.next === null || state.more) return;
  const { id, key } = tab.value;
  const mine = seq;
  state.more = true;
  await attempt(async () => {
    const r = await lib.search(saved.q, id, p.next!);
    if (mine !== seq) return;
    p.items.push(...r[key].items);
    p.next = r[key].next;
  });
  state.more = false;
}
</script>

<template>
  <input
    ref="input"
    v-model="saved.q"
    type="search"
    placeholder="O que você quer ouvir?"
    aria-label="Buscar no Spotify"
    class="mb-4 w-full rounded-app border border-app-border bg-app-panel px-4 py-3 text-app-text-strong outline-none focus:border-app-accent"
  />
  <div class="mb-4 flex gap-2">
    <button
      v-for="k in KINDS"
      :key="k.id"
      class="rounded-app px-3 py-1.5 text-sm font-semibold"
      :class="saved.tab === k.id ? 'bg-app-accent-soft text-app-accent' : 'bg-app-card text-app-text hover:bg-app-card-raised'"
      @click="saved.tab = k.id"
    >
      {{ k.label }}
    </button>
  </div>

  <p v-if="state.error" class="text-sm text-app-danger">{{ state.error }}</p>
  <p v-else-if="state.loading && !page" class="text-sm text-app-text-muted">Buscando…</p>
  <template v-else-if="page">
    <TrackList v-if="saved.tab === 'track'" :items="page.items" />
    <CardGrid v-else :items="page.items" savable />
    <p v-if="!page.items.length" class="text-sm text-app-text-muted">Nenhum resultado para "{{ saved.q }}".</p>
    <button
      v-if="page.next !== null && page.items.length"
      class="mx-auto mt-4 block rounded-app bg-app-card-raised px-4 py-2 text-sm font-semibold text-app-text-strong disabled:opacity-50"
      :disabled="state.more"
      @click="more"
    >
      {{ state.more ? "Carregando…" : "Mostrar mais" }}
    </button>
  </template>
</template>
