<script setup lang="ts">
// Ícone de volume que abre a lista de saídas de áudio.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { dsp, dspState, type AudioOutputs } from "../dsp";
import { attempt } from "../library";
import Icon from "./Icon.vue";

const root = ref<HTMLElement>();
const opened = ref(false);
const data = ref<AudioOutputs | null>(null);
const outside = (e: Event) => !root.value?.contains(e.target as Node) && close();

// Com o menu aberto, um fone conectado agora aparece sozinho.
let timer = 0;
async function load() {
  data.value = await dsp.outputs();
}
function watchOutputs() {
  timer = window.setInterval(() => load().catch(() => null), 1500);
}
async function open() {
  if (opened.value) return close();
  opened.value = true;
  watchOutputs();
  await attempt(load);
}
function close() {
  opened.value = false;
  clearInterval(timer);
}
onMounted(() => window.addEventListener("pointerdown", outside));
onUnmounted(() => {
  window.removeEventListener("pointerdown", outside);
  close();
});

const choose = (name: string | null) =>
  attempt(async () => {
    await dsp.setOutput(name);
    await load();
  });

const options = computed(() => {
  const d = data.value;
  if (!d) return [];
  const list = d.list.map((o) => ({ name: o.name as string | null, label: o.name, note: "" }));
  // A escolhida continua na lista fora da tomada: volta a tocar nela quando for conectada.
  if (d.chosen && !d.list.some((o) => o.name === d.chosen)) list.push({ name: d.chosen, label: d.chosen, note: "Desconectada; volta sozinha ao conectar" });
  return [{ name: null as string | null, label: "Padrão do Windows", note: d.list.find((o) => o.default)?.name ?? "" }, ...list];
});
</script>

<template>
  <div ref="root" class="relative flex" @keydown.esc="close" @focusout="$event.relatedTarget && !root?.contains($event.relatedTarget as Node) && close()">
    <button
      class="hover:text-app-text-strong"
      :class="{ 'text-app-accent': opened }"
      :title="data?.current ? `Saída de áudio: ${data.current}` : 'Saída de áudio'"
      aria-label="Saída de áudio"
      aria-haspopup="true"
      :aria-expanded="opened"
      @click="open"
    >
      <Icon name="volume" />
    </button>
    <div v-if="opened" class="absolute right-0 bottom-10 z-20 w-80 rounded-app border border-app-border bg-app-card-raised p-1.5 shadow-lg" role="menu" aria-label="Saídas de áudio">
      <div class="px-3 py-2 text-xs font-semibold text-app-text-muted">Tocar em</div>
      <p v-if="dspState.cable === false" class="px-3 py-2 text-sm text-app-text-muted">Sem o VB-CABLE, o som sai na saída padrão do Windows. Instale em Equalizador para escolher outra aqui.</p>
      <p v-else-if="!data" class="px-3 py-2 text-sm text-app-text-muted">Procurando…</p>
      <button
        v-for="o in dspState.cable === false ? [] : options"
        :key="o.name ?? ''"
        role="menuitemradio"
        :aria-checked="o.name === data!.chosen"
        class="flex w-full items-center gap-3 rounded-app-sm px-3 py-2 text-left hover:bg-app-card"
        @click="choose(o.name)"
      >
        <span class="min-w-0 flex-1">
          <span class="block truncate text-sm" :class="o.name === data!.chosen ? 'font-semibold text-app-accent' : 'text-app-text-strong'">{{ o.label }}</span>
          <span v-if="o.note" class="block truncate text-xs text-app-text-muted">{{ o.note }}</span>
        </span>
        <Icon v-if="o.name === data!.chosen" name="check" class="text-app-accent" />
      </button>
    </div>
  </div>
</template>
