<script setup lang="ts">
import CardGrid from "../components/CardGrid.vue";
import FilterInput from "../components/FilterInput.vue";
import LoadMore from "../components/LoadMore.vue";
import { lib, useFilter, usePaged } from "../library";

const props = defineProps<{ kind: "playlists" | "albums" }>();
const { s, more } = usePaged(props.kind, lib[props.kind]);
const { q, active, items } = useFilter(s, more);
</script>

<template>
  <h1 class="mb-4 text-2xl font-bold text-app-text-strong">{{ kind === "playlists" ? "Playlists" : "Álbuns salvos" }}</h1>
  <FilterInput v-model="q" :label="kind === 'playlists' ? 'Buscar nas suas playlists' : 'Buscar nos seus álbuns'" :status="active && !items.length && s.next === null ? 'Nada encontrado' : ''" />
  <CardGrid :items="items" />
  <LoadMore v-if="!active || s.error" :state="s" @more="more" />
</template>
