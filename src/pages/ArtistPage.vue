<script setup lang="ts">
import { ref } from "vue";
import CardGrid from "../components/CardGrid.vue";
import Icon from "../components/Icon.vue";
import LoadMore from "../components/LoadMore.vue";
import { attempt, cached, lib, usePaged, type Item } from "../library";

const props = defineProps<{ id: string }>();
const artist = ref<Item | null>(null);
attempt(async () => (artist.value = await cached(`artist:${props.id}`, () => lib.artist(props.id))));
const { s, more } = usePaged(`artist-albums:${props.id}`, (o) => lib.artistAlbums(props.id, o));
</script>

<template>
  <header v-if="artist" class="mb-6 flex items-center gap-5">
    <img v-if="artist.image" :src="artist.image" class="h-36 w-36 rounded-full object-cover" alt="" />
    <div>
      <h1 class="mb-3 text-3xl font-bold text-app-text-strong">{{ artist.name }}</h1>
      <button class="flex items-center gap-2 rounded-app bg-app-accent px-5 py-2 font-semibold text-app-on-accent" @click="attempt(() => lib.playContext(artist!.uri))">
        <Icon name="play" /> Tocar
      </button>
    </div>
  </header>
  <h2 class="mb-3 text-lg font-bold text-app-text-strong">Álbuns e singles</h2>
  <CardGrid :items="s.items" savable />
  <LoadMore :state="s" @more="more" />
</template>
