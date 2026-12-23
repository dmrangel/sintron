<script setup lang="ts">
import { computed } from "vue";
import { likes, toggleLike } from "../library";
import Icon from "./Icon.vue";

const props = defineProps<{ uri: string }>();
const liked = computed(() => likes.get(props.uri));
</script>

<template>
  <button
    v-if="liked !== undefined"
    class="hover:text-app-accent"
    :class="liked ? 'text-app-accent' : 'text-app-text-muted'"
    :title="liked ? 'Remover das curtidas' : 'Curtir'"
    :aria-label="liked ? 'Remover das curtidas' : 'Curtir'"
    :aria-pressed="liked"
    @click.stop="toggleLike(uri)"
    @dblclick.stop
  >
    <Icon name="heart" :filled="liked" />
  </button>
</template>
