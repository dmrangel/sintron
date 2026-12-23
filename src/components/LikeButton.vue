<script setup lang="ts">
import { computed } from "vue";
import { isLiked, toggleLike, type Song } from "../library";
import Icon from "./Icon.vue";

const props = defineProps<{ song: Song }>();
const liked = computed(() => isLiked(props.song));
</script>

<template>
  <button
    v-if="liked !== undefined"
    class="hover:text-app-accent"
    :class="liked ? 'text-app-accent' : 'text-app-text-muted'"
    :title="liked ? 'Remover das curtidas' : 'Curtir'"
    :aria-label="liked ? 'Remover das curtidas' : 'Curtir'"
    :aria-pressed="liked"
    @click.stop="toggleLike(song)"
    @dblclick.stop
  >
    <Icon name="heart" :filled="liked" />
  </button>
</template>
