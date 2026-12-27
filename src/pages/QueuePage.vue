<script setup lang="ts">
import { computed, onUnmounted, reactive, watch } from "vue";
import TrackList from "../components/TrackList.vue";
import { attempt, lib, type Item } from "../library";
import { api, djPlaying, player } from "../player";
import { applyOrder, playFromQueue } from "../queue";

const s = reactive({ current: null as Item | null, next: [] as Item[], loading: true, error: "" });
// Enquanto o usuário segura ou acabou de mover uma música, a resposta do Spotify não pode trocar a lista.
let held = false;
let edited = false;
let version = 0;
// A ordem que o Spotify já tem: se a fila voltou a ela, não há o que enviar (cada envio dá um corte no som).
let base: Item[] = [];
let sending = false;
const unchanged = () => !sending && base.length === s.next.length && base.every((i, n) => i.uri === s.next[n].uri);
/** Uma atualização ficou para depois do gesto. */
let missed = false;
async function load() {
  missed = edited || held;
  if (missed) return;
  try {
    const q = await lib.queue();
    // O usuário pode ter começado a mover enquanto a resposta vinha.
    missed = edited || held;
    if (!missed) {
      Object.assign(s, q, { error: "" });
      base = q.next;
    }
  } catch (e) {
    s.error = String(e);
  } finally {
    s.loading = false;
  }
}
load();
// Trocou de faixa: a fila andou. O Spotify leva um instante para atualizar.
let timer = 0;
const loadSoon = () => {
  clearTimeout(timer);
  timer = window.setTimeout(load, 1200);
};
watch(() => player.state?.track?.uri, loadSoon);

/** A música atual só pausa e continua: tocá-la de novo sozinha apagaria a fila. */
const toggle = () => (player.state?.paused ? api.resume() : api.pause());
const movable = computed(() => !djPlaying() && !!player.state?.active && !!player.state.track && s.next.length > 1);
let applyTimer = 0;
function grab() {
  held = true;
  clearTimeout(applyTimer);
}
function move(from: number, to: number) {
  edited = true;
  version++;
  clearTimeout(applyTimer);
  const next = [...s.next];
  next.splice(to, 0, ...next.splice(from, 1));
  s.next = next;
}
// Espera um pouco para juntar vários movimentos: cada envio dá um corte curto no som.
function drop() {
  held = false;
  clearTimeout(applyTimer);
  if (unchanged()) {
    edited = false;
    if (missed) loadSoon();
    return;
  }
  applyTimer = window.setTimeout(apply, 1000);
}
async function apply() {
  clearTimeout(applyTimer);
  const mine = version;
  const next = s.next;
  sending = true;
  if (await attempt(() => applyOrder(next), "Fila atualizada")) base = next;
  sending = false;
  // Se moveu outra durante o envio, essa ainda vai ser enviada.
  if (mine !== version) return;
  edited = false;
  loadSoon();
}
onUnmounted(() => {
  if (edited && !unchanged()) apply();
  clearTimeout(timer);
});
</script>

<template>
  <div class="mb-4 flex items-center">
    <h1 class="text-2xl font-bold text-app-text-strong">Fila</h1>
    <button class="ml-auto rounded-app bg-app-card-raised px-3 py-1 text-sm text-app-text-strong" @click="load">Atualizar</button>
  </div>
  <p v-if="s.error" class="text-sm text-app-danger">{{ s.error }}</p>
  <p v-else-if="s.loading" class="text-sm text-app-text-muted">Carregando…</p>
  <template v-else>
    <template v-if="s.current">
      <h2 class="mb-2 font-semibold text-app-text-muted">Tocando agora</h2>
      <TrackList :items="[s.current]" :play-item="toggle" />
    </template>
    <h2 class="mt-6 mb-2 font-semibold text-app-text-muted">A seguir</h2>
    <p v-if="djPlaying()" class="mb-2 text-sm text-app-text-muted">O DJ escolhe a ordem. Para mudar a seleção, use o botão do DJ na barra de baixo.</p>
    <TrackList :items="s.next" :play-item="(i) => playFromQueue(s.next, i)" :movable="movable" @grab="grab" @move="move" @drop="drop" />
    <p v-if="!s.next.length" class="text-sm text-app-text-muted">A fila está vazia.</p>
  </template>
</template>
