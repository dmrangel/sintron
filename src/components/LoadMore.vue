<script setup lang="ts">
// Carrega a próxima página quando o fim da lista se aproxima; em erro, espera um clique.
import { onMounted, onUnmounted, ref, watch } from "vue";

const props = defineProps<{ state: { items: unknown[]; next: number | null; loading: boolean; error: string }; empty?: string }>();
const emit = defineEmits<{ more: [] }>();
const el = ref<HTMLElement>();
let near = false;
const tryMore = () => near && !props.state.loading && !props.state.error && props.state.next !== null && emit("more");
const io = new IntersectionObserver(
  ([e]) => {
    near = e.isIntersecting;
    tryMore();
  },
  { rootMargin: "400px" },
);
onMounted(() => io.observe(el.value!));
onUnmounted(() => io.disconnect());
// `next` também: uma página vazia não muda a altura da lista, e do cache ela chega sem `loading` ser notado.
watch(() => [props.state.loading, props.state.next], tryMore, { flush: "post" });
</script>

<template>
  <div ref="el" class="py-4 text-center text-sm text-app-text-muted">
    <template v-if="state.error">
      <p class="mb-2 text-app-danger">{{ state.error }}</p>
      <button class="rounded-app bg-app-card-raised px-3 py-1 text-app-text-strong" @click="emit('more')">Tentar de novo</button>
    </template>
    <span v-else-if="state.loading">Carregando…</span>
    <span v-else-if="!state.items.length && state.next === null">{{ empty ?? "Nada por aqui." }}</span>
  </div>
</template>
