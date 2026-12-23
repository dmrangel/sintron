<script setup lang="ts">
import CardGrid from "../components/CardGrid.vue";
import LoadMore from "../components/LoadMore.vue";
import { lib, usePaged } from "../library";

const props = defineProps<{ kind: "playlists" | "albums" }>();
const { s, more } = usePaged(props.kind, lib[props.kind]);
</script>

<template>
  <h1 class="mb-4 text-2xl font-bold text-app-text-strong">{{ kind === "playlists" ? "Playlists" : "Álbuns salvos" }}</h1>
  <CardGrid :items="s.items" />
  <LoadMore :state="s" @more="more" />
</template>
