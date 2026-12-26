<script setup lang="ts">
// Instala o VB-CABLE: o Sintron baixa o pacote oficial e abre o instalador da VB-Audio.
import { onMounted, onUnmounted, ref } from "vue";
import { dsp, dspState } from "../dsp";

const busy = ref(false);
/** O instalador fechou, mas o Windows ainda não mostra o cabo. */
const waiting = ref(false);
const error = ref("");

async function install() {
  error.value = "";
  busy.value = true;
  try {
    waiting.value = !(await dsp.installCable());
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

// Instalado por fora ou depois de o instalador fechar: aparece sozinho.
let timer = 0;
const check = () => dsp.cableInstalled().catch(() => null);
onMounted(() => {
  check();
  timer = window.setInterval(() => !busy.value && !dspState.cable && check(), 2000);
});
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <div class="text-sm">
    <p v-if="dspState.cable" class="text-app-accent">VB-CABLE instalado. Se o som dos outros programas sumir, escolha de novo o seu fone ou caixa no volume do Windows.</p>
    <template v-else>
      <div class="flex flex-wrap items-center gap-3">
        <button class="rounded-app bg-app-accent px-4 py-2 font-semibold text-app-on-accent disabled:opacity-50" :disabled="busy" @click="install">
          {{ busy ? "Aguardando o instalador…" : "Instalar o VB-CABLE" }}
        </button>
        <span v-if="busy">Aceite a permissão do Windows e clique em <b class="text-app-text-strong">Install Driver</b>.</span>
      </div>
      <p v-if="waiting && !busy" class="mt-2 text-app-text-strong">Se você concluiu a instalação, reinicie o computador para o Windows reconhecer o cabo.</p>
      <p v-if="error" class="mt-2 text-app-danger">{{ error }}</p>
      <p class="mt-2 text-xs text-app-text-muted">
        É um programa da VB-Audio, gratuito e mantido por doações.
        <button class="underline hover:text-app-text-strong" @click="dsp.openCableSite()">Ver o site e doar</button>
      </p>
    </template>
  </div>
</template>
