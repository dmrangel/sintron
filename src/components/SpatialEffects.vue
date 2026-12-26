<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { CROSSFEED_PRESETS, dsp, OLD_RACE, RACE_PRESETS, sameRace, type Preset, type RaceInfo, type Space } from "../dsp";

const props = defineProps<{ preset: Preset }>();
const emit = defineEmits<{ apply: [] }>();

type Mode = Space | "crossfeed" | "race";
const mode = computed<Mode>(() =>
  props.preset.ambiophonics.enabled ? "race" : props.preset.crossfeed.enabled ? "crossfeed" : props.preset.effects.space,
);

// Um efeito espacial por vez: crossfeed (fones), R.A.C.E. (caixas) ou um dos ambientes.
function setMode(m: Mode) {
  props.preset.crossfeed.enabled = m === "crossfeed";
  props.preset.ambiophonics.enabled = m === "race";
  props.preset.effects.space = m === "crossfeed" || m === "race" ? "off" : m;
  if (m === "race" && sameRace(props.preset.ambiophonics, OLD_RACE)) return useRacePreset(RACE_PRESETS[1]);
  emit("apply");
}
function useRacePreset({ delay_us, attenuation_db, low_hz, high_hz }: (typeof RACE_PRESETS)[number]) {
  Object.assign(props.preset.ambiophonics, { delay_us, attenuation_db, low_hz, high_hz });
  emit("apply");
}

function useCrossfeedPreset(p: { cutoff_hz: number; level_db: number }) {
  props.preset.crossfeed.cutoff_hz = p.cutoff_hz;
  props.preset.crossfeed.level_db = p.level_db;
  emit("apply");
}

// O que o R.A.C.E. realmente aplica (atraso em amostras inteiras, compensação de ganho).
const race = ref<RaceInfo | null>(null);
watch(
  () => ({ ...props.preset.ambiophonics }),
  async (a) => {
    try {
      race.value = await dsp.raceInfo(a);
    } catch {
      race.value = null;
    }
  },
  { immediate: true },
);

const modes: { id: Mode; label: string; hint: string }[] = [
  { id: "off", label: "Nenhum", hint: "" },
  { id: "crossfeed", label: "Crossfeed", hint: "fones" },
  { id: "race", label: "Ambiophonic R.A.C.E.", hint: "caixas" },
  { id: "wide", label: "Amplo", hint: "" },
  { id: "room", label: "Sala 3D", hint: "" },
  { id: "orbit", label: "Órbita 8D", hint: "" },
  { id: "surround", label: "Surround", hint: "" },
  { id: "theater", label: "Cinema", hint: "" },
  { id: "holographic", label: "Holográfico", hint: "" },
];
const ABOUT: Partial<Record<Mode, string>> = {
  wide: "Abre as laterais e mantém os graves no centro.",
  room: "Acrescenta as primeiras reflexões de uma sala e um pouco do outro canal, como ouvir em caixas.",
  orbit: "O som dá uma volta em torno da cabeça a cada 8 segundos. Melhor com fones.",
  surround: "Reflexões e laterais espalhadas em volta do ouvinte.",
  theater: "Palco largo, reflexões de sala grande e graves reforçados.",
  holographic: "Laterais difusas e centro firme, para dar profundidade.",
};
</script>

<template>
  <section class="rounded-app-lg bg-app-card p-4">
    <h2 class="mb-3 font-semibold text-app-text-strong">Efeitos espaciais</h2>
    <div class="flex flex-wrap gap-2" :class="{ 'mb-4': mode !== 'off' }">
      <button
        v-for="m in modes"
        :key="m.id"
        class="rounded-app px-3 py-1.5 text-sm font-semibold"
        :class="mode === m.id ? 'bg-app-accent-soft text-app-accent' : 'bg-app-card-raised text-app-text'"
        @click="setMode(m.id)"
      >
        {{ m.label }} <span v-if="m.hint" class="font-normal text-app-text-muted">({{ m.hint }})</span>
      </button>
    </div>

    <!-- Ambientes -->
    <div v-if="ABOUT[mode]" class="flex flex-col gap-3 text-sm">
      <p class="text-app-text-muted">{{ ABOUT[mode] }}</p>
      <label class="flex items-center gap-3">
        <span class="w-32">Intensidade</span>
        <input v-model.number="preset.effects.space_amount" type="range" min="0" max="100" step="1" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-20 text-right tabular-nums">{{ preset.effects.space_amount }}%</span>
      </label>
    </div>

    <!-- Crossfeed -->
    <div v-if="mode === 'crossfeed'" class="flex flex-col gap-3 text-sm">
      <p class="text-app-text-muted">
        Mistura um pouco de cada canal no outro, filtrado e atrasado, para o som não ficar "dentro da cabeça" nos fones.
      </p>
      <div class="flex gap-2">
        <button
          v-for="p in CROSSFEED_PRESETS"
          :key="p.label"
          class="rounded-app-sm bg-app-card-raised px-3 py-1 text-app-text-strong"
          @click="useCrossfeedPreset(p)"
        >
          {{ p.label }}
        </button>
      </div>
      <label class="flex items-center gap-3">
        <span class="w-32">Corte</span>
        <input v-model.number="preset.crossfeed.cutoff_hz" type="range" min="300" max="2000" step="10" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-20 text-right tabular-nums">{{ preset.crossfeed.cutoff_hz }} Hz</span>
      </label>
      <label class="flex items-center gap-3">
        <span class="w-32">Nível</span>
        <input v-model.number="preset.crossfeed.level_db" type="range" min="1" max="15" step="0.5" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-20 text-right tabular-nums">{{ preset.crossfeed.level_db.toFixed(1) }} dB</span>
      </label>
    </div>

    <!-- R.A.C.E. -->
    <div v-if="mode === 'race'" class="flex flex-col gap-3 text-sm">
      <p class="text-app-text-muted">
        Faz o som passar da largura das <b>caixas de som</b>. Fique no meio delas, à mesma distância das duas. Não serve para fones.
      </p>
      <div role="group" aria-label="Suas caixas" class="grid grid-cols-3 gap-2">
        <button
          v-for="p in RACE_PRESETS"
          :key="p.label"
          class="rounded-app p-3 text-left"
          :class="sameRace(preset.ambiophonics, p) ? 'bg-app-accent-soft text-app-accent' : 'bg-app-card-raised text-app-text-strong'"
          :aria-pressed="sameRace(preset.ambiophonics, p)"
          @click="useRacePreset(p)"
        >
          <span class="block text-base font-semibold">{{ p.label }}</span>
          <span class="block text-xs text-app-text-muted">{{ p.hint }}</span>
        </button>
      </div>
      <label class="flex items-center gap-3">
        <span class="w-32">Atraso</span>
        <input v-model.number="preset.ambiophonics.delay_us" type="range" min="40" max="300" step="5" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-36 text-right tabular-nums">
          {{ preset.ambiophonics.delay_us }} µs
          <span class="text-app-text-muted">→ {{ race?.delay_us.toFixed(1) ?? "?" }}</span>
        </span>
      </label>
      <label class="flex items-center gap-3">
        <span class="w-32">Atenuação</span>
        <input v-model.number="preset.ambiophonics.attenuation_db" type="range" min="1" max="8" step="0.5" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-36 text-right tabular-nums">{{ preset.ambiophonics.attenuation_db.toFixed(1) }} dB</span>
      </label>
      <label class="flex items-center gap-3">
        <span class="w-32">Faixa: de</span>
        <input v-model.number="preset.ambiophonics.low_hz" type="range" min="100" max="600" step="10" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-36 text-right tabular-nums">{{ preset.ambiophonics.low_hz }} Hz</span>
      </label>
      <label class="flex items-center gap-3">
        <span class="w-32">até</span>
        <input v-model.number="preset.ambiophonics.high_hz" type="range" min="2000" max="12000" step="100" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" />
        <span class="w-36 text-right tabular-nums">{{ preset.ambiophonics.high_hz }} Hz</span>
      </label>
      <p v-if="race" class="text-xs text-app-text-muted">
        Aplicado: atraso de {{ race.delay_samples }} amostras ({{ race.delay_us.toFixed(1) }} µs a 48 kHz),
        compensação de ganho {{ race.gain_db.toFixed(1) }} dB. Para acertar de ouvido: com som só na esquerda, procure o atraso em que ele parece vir mais de lado.
      </p>
    </div>
  </section>
</template>
