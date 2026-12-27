<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, toRef, watch } from "vue";
import { dsp, dspState } from "../dsp";
import { back, checkLikes, go, lib, nav, notify } from "../library";
import { api, currentSong, djPlaying, fmtTime, player, positionAt, previous } from "../player";
import { smartOn, startSmart, stopSmart } from "../smart";
import { expanded } from "../visualizer";
import Icon from "./Icon.vue";
import LikeButton from "./LikeButton.vue";
import OutputMenu from "./OutputMenu.vue";

const emit = defineEmits<{ error: [msg: string] }>();

// Posição interpolada entre as atualizações da página do SDK (1 s).
const now = ref(Date.now());
let timer = 0;
onMounted(async () => {
  timer = window.setInterval(() => (now.value = Date.now()), 250);
  await dsp.get().catch((e) => emit("error", String(e)));
  watchDsp();
});
let gone = false;
onUnmounted(() => {
  gone = true;
  clearInterval(timer);
  clearTimeout(dspTimer);
});

// O botão do equalizador só fica verde com o DSP ligado e o CamillaDSP rodando de verdade.
let dspTimer = 0;
async function watchDsp() {
  await dsp.status().catch(() => null);
  if (gone) return;
  dspTimer = window.setTimeout(watchDsp, dspState.running ? 5000 : 1000);
}
const dspActive = computed(() => dspState.enabled && dspState.running);
const onEq = computed(() => nav.stack[nav.stack.length - 1].name === "eq" && !expanded.value);
/** Com o visualizador aberto, o equalizador pode já estar atrás dele: basta diminuir. */
function toggleEq() {
  if (onEq.value) return back();
  expanded.value = false;
  go({ name: "eq" });
}

const st = computed(() => player.state);
const position = computed(() => positionAt(now.value));
// Volume do app = volume principal do CamillaDSP (o SDK fica em 100%; o loudness acompanha este volume).
const volume = toRef(dspState, "volume");
let volBusy = false;
let volPending = false;
async function sendVolume() {
  if (volBusy) {
    volPending = true;
    return;
  }
  volBusy = true;
  try {
    await dsp.setVolume(volume.value);
  } catch (e) {
    emit("error", String(e));
  } finally {
    volBusy = false;
    if (volPending) {
      volPending = false;
      sendVolume();
    }
  }
}
/** Sem o cabo, o volume do aplicativo do Spotify não passa por aqui. */
const noVolume = computed(() => !!st.value?.external && dspState.cable === false);
const dragging = ref<number | null>(null);

const song = computed(currentSong);
// Curtida da faixa atual: consulta de novo a cada faixa, porque pode ter mudado em outro aparelho.
watch(() => st.value?.track?.uri, () => song.value && checkLikes([song.value], true), { immediate: true });
const REPEAT = ["off", "context", "track"] as const;
const nextRepeat = () => lib.setRepeat(REPEAT[((st.value?.repeat ?? 0) + 1) % 3]);

// Como no Spotify, um botão só: desligado → aleatório → inteligente → desligado.
const mixing = ref(false);
const shuffleTitle = computed(() => (smartOn.value ? "Aleatório inteligente ligado" : st.value?.shuffle ? "Aleatório ligado (de novo: inteligente)" : "Aleatório"));
async function nextShuffle() {
  if (mixing.value) return;
  mixing.value = true;
  try {
    if (smartOn.value) {
      await stopSmart();
      notify("Aleatório desligado");
    } else if (st.value?.shuffle && st.value.active && st.value.track) notify(`Aleatório inteligente: ${await startSmart()}`);
    else await lib.setShuffle(!st.value?.shuffle);
  } finally {
    mixing.value = false;
  }
}

// O DJ não aceita aleatório nem repetir. Pedir outra seleção só existe no aplicativo do Spotify; o som continua aqui.
const dj = computed(djPlaying);
async function askDj() {
  await api.openSpotifyApp();
  notify("No aplicativo do Spotify, clique no botão do DJ. O som continua no Sintron.");
}

async function run(fn: () => Promise<unknown>) {
  try {
    await fn();
  } catch (e) {
    emit("error", String(e));
  }
}

/** Pelo teclado, o controle andaria 1 ms por vez. */
function seekBy(ms: number) {
  if (st.value?.track) run(() => api.seek(Math.min(Math.max(0, positionAt() + ms), st.value!.duration)));
}
function onSeekInput(e: Event) {
  dragging.value = Number((e.target as HTMLInputElement).value);
}
function onSeekChange() {
  const ms = dragging.value;
  dragging.value = null;
  if (ms !== null) run(() => api.seek(ms));
}
</script>

<template>
  <footer class="flex h-24 items-center gap-6 border-t border-app-border bg-app-panel px-4">
    <!-- Faixa atual -->
    <div class="flex w-72 min-w-0 items-center gap-3">
      <img v-if="st?.track?.image" :src="st.track.image" class="h-14 w-14 rounded-app-sm object-cover" alt="" />
      <div v-else class="h-14 w-14 rounded-app-sm bg-app-card" />
      <div class="min-w-0">
        <div class="truncate font-semibold text-app-text-strong">{{ st?.track?.name ?? "Nada tocando" }}</div>
        <div class="truncate text-sm text-app-text-muted">{{ st?.track?.artists ?? "" }}</div>
      </div>
      <LikeButton v-if="song" :song="song" class="ml-1" />
    </div>

    <!-- Controles e progresso -->
    <div class="flex flex-1 flex-col items-center gap-1">
      <div class="flex items-center gap-4">
        <button v-if="!st?.external"  class="relative disabled:opacity-50" :class="[st?.shuffle || smartOn ? 'text-app-accent' : 'text-app-text-muted hover:text-app-text-strong', { invisible: dj }]" :title="shuffleTitle" :aria-label="shuffleTitle" :aria-pressed="st?.shuffle || smartOn" :disabled="mixing" @click="run(nextShuffle)">
          <Icon name="shuffle" /><span v-if="smartOn" class="absolute -top-1.5 -right-2 text-[10px] font-bold">✦</span>
        </button>
        <button class="hover:text-app-text-strong" title="Anterior" aria-label="Anterior" @click="run(previous)"><Icon name="prev" /></button>
        <button
          class="flex h-10 w-10 items-center justify-center rounded-full bg-app-text-strong text-app-bg hover:scale-105"
          :title="st?.paused === false ? 'Pausar' : 'Tocar'"
          :aria-label="st?.paused === false ? 'Pausar' : 'Tocar'"
          @click="run(st?.paused === false ? api.pause : api.resume)"
        >
          <Icon :name="st?.paused === false ? 'pause' : 'play'" />
        </button>
        <button class="hover:text-app-text-strong" title="Próxima" aria-label="Próxima" @click="run(api.next)"><Icon name="next" /></button>
        <button v-if="dj" class="text-app-accent hover:brightness-110" title="Pedir outra seleção ao DJ (abre o aplicativo do Spotify)" aria-label="Pedir ao DJ" @click="run(askDj)">
          <Icon name="dj" />
        </button>
        <button v-else-if="!st?.external" class="relative" :class="st?.repeat ? 'text-app-accent' : 'text-app-text-muted hover:text-app-text-strong'" :title="['Repetir', 'Repetindo a lista', 'Repetindo a faixa'][st?.repeat ?? 0]" aria-label="Repetir" @click="run(nextRepeat)">
          <Icon name="repeat" /><span v-if="st?.repeat === 2" class="absolute -top-1 -right-1.5 text-[10px] font-bold">1</span>
        </button>
      </div>
      <div class="flex w-full max-w-xl items-center gap-2 text-xs text-app-text-muted">
        <span class="w-10 text-right">{{ fmtTime(dragging ?? position) }}</span>
        <input
          type="range"
          aria-label="Posição na faixa"
          min="0"
          :max="st?.duration || 1"
          :value="dragging ?? position"
          class="flex-1 accent-[var(--app-accent)]"
          :disabled="!st?.track"
          @keydown.left.prevent="seekBy(-5000)"
          @keydown.right.prevent="seekBy(5000)"
          @input="onSeekInput"
          @change="onSeekChange"
        />
        <span class="w-10">{{ fmtTime(st?.duration ?? 0) }}</span>
      </div>
    </div>

    <!-- Volume -->
    <div class="flex w-72 items-center gap-2 text-app-text-muted">
      <button
        class="mr-1 flex items-center gap-1.5 rounded-full px-3 py-1.5 text-sm font-bold hover:brightness-110"
        :class="[dspActive ? 'bg-app-accent text-app-on-accent' : 'bg-app-card text-app-text-muted', { 'ring-2 ring-app-accent ring-offset-2 ring-offset-app-panel': onEq }]"
        :title="dspActive ? 'Equalizador: DSP ativo' : dspState.cable === false ? 'Equalizador: falta instalar o VB-CABLE' : dspState.enabled ? 'Equalizador: o DSP não está rodando' : 'Equalizador: DSP desligado'"
        aria-label="Equalizador"
        :aria-pressed="onEq"
        @click="toggleEq"
      >
        <Icon name="eq" /> EQ
      </button>
      <button
        class="mr-2 hover:text-app-text-strong disabled:opacity-40"
        title="Ver a letra no Spotify (abre o navegador)"
        aria-label="Ver a letra no Spotify"
        :disabled="!st?.track"
        @click="run(api.openLyrics)"
      >
        <Icon name="lyrics" />
      </button>
      <OutputMenu />
      <input
        v-model.number="volume"
        type="range"
        aria-label="Volume"
        min="0"
        max="100"
        class="flex-1 accent-[var(--app-accent)] disabled:opacity-40"
        :disabled="noVolume"
        :title="noVolume ? 'Sem o VB-CABLE, ajuste o volume no próprio Spotify' : undefined"
        @input="sendVolume"
      />
      <span class="w-8 text-right text-xs tabular-nums">{{ volume }}</span>
    </div>
  </footer>
</template>
