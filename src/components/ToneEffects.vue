<script setup lang="ts">
import { QUICK_SOUNDS, type Effects, type Preset } from "../dsp";

const props = defineProps<{ preset: Preset }>();
const emit = defineEmits<{ apply: [] }>();

type Amount = "bass_db" | "treble_db" | "width" | "clarity" | "reverb";
const db = (v: number) => `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
const percent = (v: number) => `${v}%`;
const SLIDERS: { key: Amount; label: string; min: number; max: number; step: number; zero: number; show: (v: number) => string }[] = [
  { key: "bass_db", label: "Graves", min: -12, max: 12, step: 0.5, zero: 0, show: db },
  { key: "treble_db", label: "Agudos", min: -12, max: 12, step: 0.5, zero: 0, show: db },
  { key: "clarity", label: "Clareza", min: 0, max: 100, step: 1, zero: 0, show: percent },
  { key: "width", label: "Largura do estéreo", min: 0, max: 200, step: 1, zero: 100, show: percent },
  { key: "reverb", label: "Ambiência (reverb)", min: 0, max: 100, step: 1, zero: 0, show: percent },
];

function set(change: Partial<Effects>) {
  Object.assign(props.preset.effects, change);
  emit("apply");
}
</script>

<template>
  <section class="rounded-app-lg bg-app-card p-4 text-sm">
    <h2 class="mb-3 font-semibold text-app-text-strong">Timbre e ambiência</h2>
    <div class="mb-4 flex flex-wrap gap-2">
      <button v-for="q in QUICK_SOUNDS" :key="q.label" class="rounded-app-sm bg-app-card-raised px-3 py-1 text-app-text-strong" @click="set(q.effects)">
        {{ q.label }}
      </button>
    </div>
    <div class="flex flex-col gap-3">
      <label v-for="s in SLIDERS" :key="s.key" class="flex items-center gap-3">
        <span class="w-40">{{ s.label }}</span>
        <input
          v-model.number="preset.effects[s.key]"
          type="range"
          :min="s.min"
          :max="s.max"
          :step="s.step"
          class="flex-1 accent-[var(--app-accent)]"
          @input="emit('apply')"
          @dblclick="set({ [s.key]: s.zero })"
        />
        <span class="w-20 text-right tabular-nums">{{ s.show(preset.effects[s.key]) }}</span>
      </label>
    </div>
    <div class="mt-4 flex flex-wrap gap-x-6 gap-y-2">
      <label class="flex items-center gap-2" title="Cria harmônicos dos graves: dá peso em fones e caixas pequenas">
        <input v-model="preset.effects.exciter" type="checkbox" class="accent-[var(--app-accent)]" @change="emit('apply')" /> Realce harmônico dos graves
      </label>
      <label class="flex items-center gap-2" title="Reforça o fundo e corta logo acima: grave cheio sem embolar">
        <input v-model="preset.effects.pultec" type="checkbox" class="accent-[var(--app-accent)]" @change="emit('apply')" /> Graves Pultec EQP-1A
      </label>
    </div>
  </section>
</template>
