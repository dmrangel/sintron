<script setup lang="ts">
import { computed, watch } from "vue";
import { attempt, checkLikes, go, isLiked, lib, markLiked, sameSong, songOf, type Item } from "../library";
import { currentSong, fmtTime, player } from "../player";
import Icon from "./Icon.vue";
import LikeButton from "./LikeButton.vue";

const props = defineProps<{
  items: Item[];
  /** Álbum/playlist: toca o contexto a partir da faixa. Sem contexto, toca a própria lista. */
  context?: string;
  hideAlbum?: boolean;
  /** Lista das próprias curtidas: não precisa consultar o Spotify. */
  allLiked?: boolean;
}>();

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
  attempt(() =>
    props.context
      ? lib.playContext(props.context, t.uri)
      : lib.playTracks(props.items.slice(i, i + 100).filter((x) => x.playable).map((x) => x.uri)),
  );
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
  <ul>
    <li
      v-for="(t, i) in items"
      :key="i + t.uri"
      class="track group flex items-center gap-3 rounded-app-sm px-2 py-1.5 hover:bg-app-card"
      :class="{ 'opacity-40': !t.playable }"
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
