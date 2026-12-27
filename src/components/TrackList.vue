<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import { attempt, checkLikes, go, isLiked, lib, markLiked, sameSong, songOf, type Item } from "../library";
import { currentSong, fmtTime, player } from "../player";
import { LIKED_ORIGIN, setSource } from "../queue";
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
  /** Carrega mais da lista de origem antes de tocar: o Spotify só toca o que foi mandado. */
  fill?: (from: Item) => Promise<void>;
  /** A lista cuida do próprio toque (fila). */
  playItem?: (i: number) => Promise<unknown>;
  /** Mostra a alça de arrastar. */
  movable?: boolean;
}>();
const emit = defineEmits<{ grab: []; move: [from: number, to: number]; drop: [] }>();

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

// Dois cliques na capa são um pedido só: cada um recomeçaria a música.
let starting = false;
async function play(i: number) {
  const t = props.items[i];
  if (!t.playable || starting) return;
  starting = true;
  await attempt(async () => {
    if (props.playItem) return props.playItem(i);
    await props.fill?.(t);
    await nextTick();
    const all = props.all ?? props.items;
    const rest = all.slice(Math.max(0, all.indexOf(t))).filter((x) => x.playable).map((x) => x.uri);
    await (props.context ? lib.playContext(props.context, t.uri) : lib.playTracks(rest.slice(0, 100)));
    const songs = all.filter((x) => x.playable);
    setSource(songs.map((x) => x.uri), songs, props.allLiked ? LIKED_ORIGIN : undefined);
  });
  starting = false;
}
// Chave estável (a mesma música pode repetir): ao mover, a linha muda de lugar em vez de ser recriada.
const keys = computed(() => {
  const count = new Map<string, number>();
  return props.items.map((t) => {
    const n = count.get(t.uri) ?? 0;
    count.set(t.uri, n + 1);
    return `${t.uri}#${n}`;
  });
});

// Arrastar pela alça. A linha segurada segue o mouse (só transform, que não refaz o layout) e as outras
// deslizam para abrir espaço. Eventos na janela, para continuar valendo com o mouse fora da lista.
const list = ref<HTMLElement>();
const dragging = ref<number | null>(null);
const lift = ref(0);
let grabbedAt = 0;
const geometry = () => {
  const r = list.value!.getBoundingClientRect();
  return { top: r.top, row: r.height / props.items.length };
};
const slide = (el: Element | undefined, fromY: number) => {
  if (!el?.animate || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  el.animate([{ transform: `translateY(${fromY}px)` }, { transform: "none" }], { duration: 150, easing: "ease-out" });
};
function grab(i: number, e: PointerEvent) {
  if (e.button !== 0 || !list.value) return;
  e.preventDefault();
  const { top, row } = geometry();
  // Pega a linha onde ela está na tela: ela pode ainda estar deslizando.
  grabbedAt = Math.min(row, Math.max(0, e.clientY - top - i * row));
  lift.value = 0;
  dragging.value = i;
  emit("grab");
  window.addEventListener("pointermove", drag);
  window.addEventListener("pointerup", release);
  window.addEventListener("pointercancel", release);
}
async function drag(e: PointerEvent) {
  const from = dragging.value;
  if (from === null || !list.value) return;
  const { top, row } = geometry();
  const last = props.items.length - 1;
  // O lugar é o do centro da linha segurada, não o da ponta do mouse.
  const y = Math.min(last * row, Math.max(0, e.clientY - top - grabbedAt));
  const to = Math.round(y / row);
  lift.value = y - to * row;
  // Perto da borda, a lista rola junto.
  const box = list.value.closest("main");
  const r = box?.getBoundingClientRect();
  if (box && r) box.scrollTop += e.clientY < r.top + 40 ? -12 : e.clientY > r.bottom - 40 ? 12 : 0;
  if (to === from) return;
  dragging.value = to;
  emit("move", from, to);
  await nextTick();
  const step = to > from ? 1 : -1;
  for (let k = from; k !== to; k += step) slide(list.value?.children[k], step * row);
}
function release() {
  window.removeEventListener("pointermove", drag);
  window.removeEventListener("pointerup", release);
  window.removeEventListener("pointercancel", release);
  if (dragging.value === null) return;
  slide(list.value?.children[dragging.value], lift.value);
  dragging.value = null;
  emit("drop");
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
  <ul ref="list" :class="{ 'cursor-grabbing select-none': dragging !== null }">
    <li
      v-for="(t, i) in items"
      :key="keys[i]"
      class="group flex items-center gap-3 rounded-app-sm px-2 py-1.5 hover:bg-app-card"
      :class="{ 'opacity-40': !t.playable, 'content-auto': !movable, 'held relative z-10 bg-app-card-raised shadow-lg ring-2 ring-app-accent': dragging === i }"
      :style="dragging === i ? { transform: `translateY(${lift}px) scale(1.01)` } : undefined"
      @dblclick="play(i)"
    >
      <button
        class="relative flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-app-sm bg-app-card-raised"
        :disabled="!t.playable"
        :aria-label="`Tocar ${t.name}`"
        @click="$event.detail < 2 && play(i)"
        @dblclick.stop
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
/* Listas longas (curtidas): o navegador só desenha as linhas visíveis. Na fila não: cortaria a sombra da
   linha segurada, e a altura estimada das de fora da tela atrapalharia a conta da posição. */
.content-auto {
  content-visibility: auto;
  contain-intrinsic-size: auto 52px;
}
</style>
