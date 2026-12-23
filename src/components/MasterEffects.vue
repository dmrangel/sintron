<script setup lang="ts">
import type { Effects, Preset } from "../dsp";

const props = defineProps<{ preset: Preset }>();
const emit = defineEmits<{ apply: [] }>();

const SATURATION: { id: Effects["saturation"]; label: string }[] = [
  { id: "off", label: "Nenhuma" },
  { id: "triode", label: "Válvula" },
  { id: "tape", label: "Fita" },
  { id: "transformer", label: "Transformador" },
];
const DAC: { id: Effects["dac"]; label: string }[] = [
  { id: "linear", label: "Fase linear" },
  { id: "minimum", label: "Fase mínima" },
  { id: "nos", label: "NOS R2R" },
];
const CHECKS: { key: "air" | "dynamics" | "auto_gain"; label: string; hint: string }[] = [
  { key: "air", label: "Restaurar agudos", hint: "recria o brilho que a compressão do arquivo tira" },
  { key: "dynamics", label: "Restaurar dinâmica", hint: "devolve o ataque de gravações comprimidas" },
  { key: "auto_gain", label: "Nivelar volume", hint: "aproxima o volume de músicas diferentes" },
];

function set(change: Partial<Effects>) {
  Object.assign(props.preset.effects, change);
  emit("apply");
}
const tone = (v: number) => (v ? `${v > 0 ? "+" : ""}${v} st` : "original");
const pick = (on: boolean) => (on ? "bg-app-accent-soft text-app-accent" : "bg-app-card-raised text-app-text");
</script>

<template>
  <section class="rounded-app-lg bg-app-card p-4 text-sm">
    <h2 class="mb-3 font-semibold text-app-text-strong">Masterização</h2>
    <div class="flex flex-col gap-3">
      <div class="flex items-center gap-3">
        <span class="w-40">Saturação</span>
        <div class="flex flex-wrap gap-2">
          <button v-for="s in SATURATION" :key="s.id" class="rounded-app px-3 py-1.5 font-semibold" :class="pick(preset.effects.saturation === s.id)" @click="set({ saturation: s.id })">
            {{ s.label }}
          </button>
        </div>
      </div>
      <div class="flex items-center gap-3">
        <span class="w-40">Filtro de DAC</span>
        <div class="flex flex-wrap gap-2">
          <button v-for="d in DAC" :key="d.id" class="rounded-app px-3 py-1.5 font-semibold" :class="pick(preset.effects.dac === d.id)" @click="set({ dac: d.id })">
            {{ d.label }}
          </button>
        </div>
      </div>
      <label class="flex items-center gap-3" title="Muda o tom sem mudar a velocidade">
        <span class="w-40">Tom</span>
        <input v-model.number="preset.effects.semitones" type="range" min="-12" max="12" step="1" class="flex-1 accent-[var(--app-accent)]" @input="emit('apply')" @dblclick="set({ semitones: 0 })" />
        <span class="w-20 text-right tabular-nums">{{ tone(preset.effects.semitones) }}</span>
      </label>
      <label class="flex items-center gap-2">
        <input v-model="preset.effects.a432" type="checkbox" class="accent-[var(--app-accent)]" @change="emit('apply')" /> Afinação A = 432 Hz
      </label>
      <label v-for="c in CHECKS" :key="c.key" class="flex items-center gap-2">
        <input v-model="preset.effects[c.key]" type="checkbox" class="accent-[var(--app-accent)]" @change="emit('apply')" />
        {{ c.label }} <span class="text-app-text-muted">({{ c.hint }})</span>
      </label>
    </div>
  </section>
</template>
