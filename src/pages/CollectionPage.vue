<script setup lang="ts">
// Curtidas, playlist e álbum: cabeçalho + lista de faixas.
import { computed, ref, watch } from "vue";
import FilterInput from "../components/FilterInput.vue";
import Icon from "../components/Icon.vue";
import LikeButton from "../components/LikeButton.vue";
import LoadMore from "../components/LoadMore.vue";
import TrackList from "../components/TrackList.vue";
import { attempt, canSave, checkLikes, go, lib, songOf, useFilter, usePaged, type CollectionRoute, type Item } from "../library";
import { setSource } from "../queue";

const props = defineProps<{ route: CollectionRoute }>();
const r = props.route;
const info = ref<Item | null>(r.name === "playlist" ? r.item : null);

const { s, more } =
  r.name === "playlist"
    ? usePaged(`playlist:${r.item.id}`, (o) => lib.playlistItems(r.item.id, o))
    : r.name === "album"
      ? usePaged(`album:${r.id}`, async (o) => {
          const d = await lib.album(r.id, o);
          albumInfo.set(r.id, d.info);
          return d.page;
        })
      : usePaged("liked", lib.liked);

const head = computed(() => info.value ?? (r.name === "album" && s.items.length ? (albumInfo.get(r.id) ?? null) : null));
const title = computed(() => (r.name === "liked" ? "Músicas curtidas" : (head.value?.name ?? "")));
const context = computed(() => (r.name === "liked" ? undefined : head.value?.uri));

function playAll() {
  const uris = s.items.filter((t) => t.playable).map((t) => t.uri);
  attempt(async () => {
    await (context.value ? lib.playContext(context.value) : lib.playTracks(uris.slice(0, 100)));
    setSource(uris);
  });
}

const { q, active, items } = useFilter(s, more);
const status = computed(() => {
  if (!active.value) return "";
  const found = `${items.value.length} ${items.value.length === 1 ? "encontrada" : "encontradas"}`;
  return s.next !== null && !s.error ? `${found} · procurando em ${s.items.length} de ${s.total}…` : found;
});
const savable = computed(() => (head.value && canSave(head.value) ? head.value : null));
watch(savable, (i) => i && checkLikes([songOf(i)]), { immediate: true });
</script>

<script lang="ts">
// Guardado fora da instância: a lista pode vir do cache sem chamar o Spotify de novo.
import type { Item as AlbumItem } from "../library";
const albumInfo = new Map<string, AlbumItem>();
</script>

<template>
  <header class="mb-6 flex items-end gap-5">
    <div class="flex h-40 w-40 shrink-0 items-center justify-center overflow-hidden rounded-app-lg bg-app-card text-app-accent">
      <img v-if="head?.image" :src="head.image" class="h-full w-full object-cover" alt="" />
      <Icon v-else :name="r.name === 'liked' ? 'heart' : 'disc'" filled class="h-14 w-14" />
    </div>
    <div class="min-w-0">
      <h1 class="mb-1 line-clamp-2 text-3xl font-bold text-app-text-strong">{{ title }}</h1>
      <p class="mb-4 text-sm text-app-text-muted">
        <template v-if="r.name === 'album' && head">
          <button v-for="a in head.artists" :key="a.id" class="mr-2 hover:text-app-text-strong hover:underline" @click="go({ name: 'artist', id: a.id })">{{ a.name }}</button>
          · {{ s.total }} faixas
        </template>
        <template v-else-if="r.name === 'liked'">{{ s.total }} músicas</template>
        <template v-else>{{ head?.subtitle }}</template>
      </p>
      <div class="flex items-center gap-4">
      <button
        class="flex items-center gap-2 rounded-app bg-app-accent px-5 py-2 font-semibold text-app-on-accent disabled:opacity-50"
        :disabled="!s.items.length"
        @click="playAll"
      >
        <Icon name="play" /> Tocar
      </button>
      <LikeButton v-if="savable" :song="songOf(savable)" />
      </div>
    </div>
  </header>
  <FilterInput v-model="q" :label="r.name === 'liked' ? 'Buscar nas curtidas' : r.name === 'album' ? 'Buscar neste álbum' : 'Buscar nesta playlist'" :status="status" />
  <TrackList :items="items" :all="s.items" :context="context" :hide-album="r.name === 'album'" :all-liked="r.name === 'liked'" />
  <LoadMore v-if="!active || s.error" :state="s" @more="more" />
</template>
