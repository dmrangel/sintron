<script setup lang="ts">
import { computed } from "vue";
import { canLike, isLiked, toggleLike, type Song } from "../library";
import Icon from "./Icon.vue";

const props = defineProps<{ song: Song }>();
const liked = computed(() => isLiked(props.song));
const label = computed(() =>
  props.song.uri.startsWith("spotify:track:") ? (liked.value ? "Remover das curtidas" : "Curtir") : liked.value ? "Remover da biblioteca" : "Salvar na biblioteca",
);
</script>

<template>
  <button
    v-if="canLike(song)"
    class="hover:text-app-accent"
    :class="liked ? 'text-app-accent' : 'text-app-text-muted'"
    :title="label"
    :aria-label="label"
    :aria-pressed="liked"
    @click.stop="toggleLike(song)"
    @dblclick.stop
  >
    <Icon name="heart" :filled="!!liked" />
  </button>
</template>
