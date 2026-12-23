<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { attempt, checkLikes, go, isLiked, lib, markLiked, sameSong, songOf, type Item } from "../library";
import { currentSong, fmtTime, player } from "../player";
import { setSource } from "../queue";
import Icon from "./Icon.vue";
import LikeButton from "./LikeButton.vue";

const props = defineProps<{
  items: Item[];
  /** Álbum/playlist: toca o contexto a partir da faixa. Sem contexto, toca a própria lista. */
  context?: string;
  hideAlbum?: boolean;
  /** Lista das próprias curtidas: não precisa consultar o Spotify. */
  allLiked?: boolean;
  /** Lista completa, quando `items` está filtrada: tocar segue por ela. */
  all?: Item[];
  /** Mostra a alça de arrastar. */
  movable?: boolean;
}>();
const emit = defineEmits<{ move: [from: number, to: number]; drop: [] }>();

// Só as faixas novas de cada página; descurtir aqui mantém a linha na tela, para poder desfazer.
const seen = new Set<string>();
watch(
  () => props.items.map(songOf),
  (songs) => {
    const fresh = songs.filter((s) => !seen.has(s.uri));
    fresh.forEach((s) => seen.add(s.uri));
    if (props.allLiked) markLiked(fresh);
    else checkLikes(fresh);
  },
  { immediate: true },
);

function play(i: number) {
  const t = props.items[i];
  if (!t.playable) return;
  const all = props.all ?? props.items;
  const rest = all.slice(Math.max(0, all.indexOf(t))).filter((x) => x.playable).map((x) => x.uri);
  attempt(async () => {
    await (props.context ? lib.playContext(props.context, t.uri) : lib.playTracks(rest.slice(0, 100)));
    setSource(all.filter((x) => x.playable).map((x) => x.uri));
  });
}
// Arrastar pela alça. Eventos na janela: a linha é recriada ao mudar de lugar e perderia a captura.
const list = ref<HTMLElement>();
const dragging = ref<number | null>(null);
function grab(i: number, e: PointerEvent) {
  if (e.button !== 0) return;
  e.preventDefault();
  dragging.value = i;
  window.addEventListener("pointermove", drag);
  window.addEventListener("pointerup", release);
  window.addEventListener("pointercancel", release);
}
function drag(e: PointerEvent) {
  const from = dragging.value;
  if (from === null || !list.value) return;
  const rows = [...list.value.children].map((c) => c.getBoundingClientRect());
  let to = rows.findIndex((r) => e.clientY < r.bottom);
  if (to < 0) to = rows.length - 1;
  if (to !== from) {
    emit("move", from, to);
    dragging.value = to;
  }
  // Perto da borda, a lista rola junto.
  const box = list.value.closest("main");
  const r = box?.getBoundingClientRect();
  if (box && r) box.scrollTop += e.clientY < r.top + 40 ? -12 : e.clientY > r.bottom - 40 ? 12 : 0;
}
function release() {
  window.removeEventListener("pointermove", drag);
  window.removeEventListener("pointerup", release);
  window.removeEventListener("pointercancel", release);
  if (dragging.value !== null) emit("drop");
  dragging.value = null;
}
onUnmounted(release);
function moveBy(i: number, step: number) {
  const to = i + step;
  if (to < 0 || to >= props.items.length) return;
  emit("move", i, to);
  emit("drop");
  requestAnimationFrame(() => list.value?.children[to]?.querySelector<HTMLElement>(".grip")?.focus());
}

// O URI exato, se estiver na lista; senão, outra versão da mesma música.
const playing = computed(() => player.state?.track?.uri);
const exact = computed(() => props.items.some((t) => t.uri === playing.value));
function isCurrent(t: Item) {
  if (exact.value || !playing.value) return t.uri === playing.value;
  const s = currentSong();
  return !!s && sameSong(s, songOf(t));
}
</script>

<template>
  <ul ref="list" :class="{ 'select-none': dragging !== null }">
    <li
      v-for="(t, i) in items"
      :key="i + t.uri"
      class="track group flex items-center gap-3 rounded-app-sm px-2 py-1.5 hover:bg-app-card"
      :class="{ 'opacity-40': !t.playable, 'bg-app-card-raised': dragging === i }"
      @dblclick="play(i)"
    >
      <button
        class="relative flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-app-sm bg-app-card-raised"
        :disabled="!t.playable"
        :aria-label="`Tocar ${t.name}`"
        @click="play(i)"
      >
        <img v-if="t.image" :src="t.image" loading="lazy" class="h-full w-full object-cover" alt="" />
        <span class="absolute inset-0 flex items-center justify-center bg-app-card-raised text-app-text-strong opacity-0 group-hover:opacity-90 group-focus-within:opacity-90">
          <Icon name="play" />
        </span>
      </button>
      <div class="min-w-0 flex-1">
        <div class="truncate font-medium" :class="isCurrent(t) ? 'text-app-accent' : 'text-app-text-strong'">{{ t.name }}</div>
        <div class="truncate text-sm text-app-text-muted">
          <template v-if="t.artists.length">
            <template v-for="(a, n) in t.artists" :key="a.id">
              <span v-if="n">, </span>
              <button class="hover:text-app-text-strong hover:underline" @click.stop="go({ name: 'artist', id: a.id })">{{ a.name }}</button>
            </template>
          </template>
          <template v-else>{{ t.subtitle }}</template>
        </div>
      </div>
      <button
        v-if="!hideAlbum && t.album"
        class="hidden w-1/3 truncate text-left text-sm text-app-text-muted hover:text-app-text-strong hover:underline lg:block"
        @click.stop="go({ name: 'album', id: t.album.id })"
      >
        {{ t.album.name }}
      </button>
      <span class="flex w-5 shrink-0" :class="{ 'opacity-0 focus-within:opacity-100 group-hover:opacity-100': !isLiked(songOf(t)) }">
        <LikeButton :song="songOf(t)" />
      </span>
      <button
        class="text-app-text-muted opacity-0 hover:text-app-text-strong focus-visible:opacity-100 group-hover:opacity-100"
        title="Adicionar à fila"
        aria-label="Adicionar à fila"
        :disabled="!t.playable"
        @click.stop="attempt(() => lib.queueAdd(t.uri), 'Adicionada à fila')"
        @dblclick.stop
      >
        <Icon name="plus" />
      </button>
      <button
        v-if="movable"
        class="grip order-last touch-none text-app-text-muted hover:text-app-text-strong"
        :class="dragging === i ? 'cursor-grabbing' : 'cursor-grab'"
        title="Arraste para mover (ou use as setas ↑ ↓)"
        :aria-label="`Mover ${t.name}`"
        @pointerdown="grab(i, $event)"
        @keydown.up.prevent="moveBy(i, -1)"
        @keydown.down.prevent="moveBy(i, 1)"
        @click.stop
        @dblclick.stop
      >
        <Icon name="grip" />
      </button>
      <span class="w-12 text-right text-sm tabular-nums text-app-text-muted">{{ t.duration_ms ? fmtTime(t.duration_ms) : "" }}</span>
    </li>
  </ul>
</template>

<style scoped>
/* Listas longas (curtidas): o navegador só desenha as linhas visíveis. */
.track {
  content-visibility: auto;
  contain-intrinsic-size: auto 52px;
}
</style>
