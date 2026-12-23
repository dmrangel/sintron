<script setup lang="ts">
import { watch } from "vue";
import { attempt, canSave, checkLikes, isLiked, lib, open, songOf, type Item } from "../library";
import { setSource } from "../queue";
import Icon from "./Icon.vue";
import LikeButton from "./LikeButton.vue";

/** savable: mostra o coração para salvar álbuns e playlists (busca e artista). */
const props = defineProps<{ items: Item[]; savable?: boolean }>();
watch(
  () => (props.savable ? props.items.filter(canSave).map(songOf) : []),
  (songs) => songs.length && checkLikes(songs),
  { immediate: true },
);
async function play(i: Item) {
  if (await attempt(() => lib.playContext(i.uri))) setSource([]);
}
</script>

<template>
  <div class="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3">
    <div v-for="(i, n) in items" :key="n + i.uri" class="group relative rounded-app bg-app-card p-3 hover:bg-app-card-raised">
      <button class="block w-full text-left" @click="open(i)">
        <div
          class="mb-2 flex aspect-square items-center justify-center overflow-hidden bg-app-panel text-app-text-muted"
          :class="i.kind === 'artist' ? 'rounded-full' : 'rounded-app-sm'"
        >
          <img v-if="i.image" :src="i.image" loading="lazy" class="h-full w-full object-cover" alt="" />
          <Icon v-else :name="i.kind === 'artist' ? 'user' : 'disc'" />
        </div>
        <div class="truncate font-medium text-app-text-strong">{{ i.name }}</div>
        <div class="truncate text-sm text-app-text-muted">{{ i.subtitle }}</div>
      </button>
      <button
        class="absolute right-5 bottom-16 flex h-10 w-10 items-center justify-center rounded-full bg-app-accent text-app-on-accent opacity-0 shadow-lg focus-visible:opacity-100 group-hover:opacity-100"
        :aria-label="`Tocar ${i.name}`"
        @click="play(i)"
      >
        <Icon name="play" />
      </button>
      <span
        v-if="savable && canSave(i)"
        class="absolute top-5 right-5 flex rounded-full bg-app-panel p-1.5 shadow-lg empty:hidden"
        :class="{ 'opacity-0 focus-within:opacity-100 group-hover:opacity-100': !isLiked(songOf(i)) }"
      >
        <LikeButton :song="songOf(i)" />
      </span>
    </div>
  </div>
</template>
