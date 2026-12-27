<script setup lang="ts">
// Curva de resposta com pontos arrastáveis: arrastar = frequência e ganho; roda do mouse = Q;
// duplo clique no vazio = nova banda; duplo clique num ponto = zera o ganho; Delete = remove.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { hasGain, type Band, type Preset } from "../dsp";
import { sumDb } from "../response";

const props = defineProps<{ preset: Preset; dimmed: boolean }>();
const emit = defineEmits<{ apply: [] }>();
const selected = defineModel<number>("selected", { required: true });

const H = 240;
const RANGE = 18; // ±dB visíveis
const [FMIN, FMAX] = [20, 20000];
const svg = ref<SVGSVGElement>();
const W = ref(800);
const ro = new ResizeObserver(([e]) => (W.value = Math.max(300, e.contentRect.width)));
onMounted(() => ro.observe(svg.value!));
onUnmounted(() => ro.disconnect());

const x = (f: number) => (Math.log(f / FMIN) / Math.log(FMAX / FMIN)) * W.value;
const fx = (px: number) => FMIN * (FMAX / FMIN) ** (px / W.value);
const y = (db: number) => H / 2 - (db / RANGE) * (H / 2);
const dy = (py: number) => ((H / 2 - py) / (H / 2)) * RANGE;
const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

const freqs = Array.from({ length: 241 }, (_, i) => FMIN * (FMAX / FMIN) ** (i / 240));
const line = (db: number[]) => db.map((v, i) => `${i ? "L" : "M"}${x(freqs[i]).toFixed(1)},${y(clamp(v, -60, 60)).toFixed(1)}`).join("");

const corr = computed(() => (props.preset.correction?.enabled ? props.preset.correction : null));
const user = computed(() => sumDb(props.preset.filters, freqs));
const fix = computed(() => (corr.value ? sumDb(corr.value.filters, freqs) : null));
const total = computed(() => user.value.map((v, i) => v + (fix.value?.[i] ?? 0)));
// Quanto a curva + pré-amplificação passam de 0 dB: é o que o limiter teria de segurar.
const peak = computed(() => Math.max(...total.value) + props.preset.preamp_db + (corr.value?.preamp_db ?? 0));

const pointY = (b: Band) => y(clamp(hasGain(b.type) ? b.gain_db : 0, -RANGE, RANGE));
const GRID = [50, 100, 200, 500, 1000, 2000, 5000, 10000];
const label = (f: number) => (f >= 1000 ? `${f / 1000}k` : `${f}`);

function pos(e: MouseEvent) {
  const r = svg.value!.getBoundingClientRect();
  return { px: clamp(e.clientX - r.left, 0, W.value), py: clamp(((e.clientY - r.top) / r.height) * H, 0, H) };
}
const roundF = (f: number) => (f < 1000 ? Math.round(f) : Math.round(f / 10) * 10);

let drag: number | null = null;
function down(e: PointerEvent, i: number) {
  if (e.button !== 0) return;
  drag = selected.value = i;
  // No ponto, não no svg: quem prende o ponteiro recebe também o duplo clique, e no svg ele cria outra banda.
  (e.currentTarget as Element).setPointerCapture(e.pointerId);
}
function move(e: PointerEvent) {
  const b = drag === null ? null : props.preset.filters[drag];
  if (!b) return;
  const { px, py } = pos(e);
  b.freq = roundF(clamp(fx(px), FMIN, FMAX));
  if (hasGain(b.type)) b.gain_db = Math.round(clamp(dy(py), -15, 15) * 10) / 10;
  emit("apply");
}
const up = () => (drag = null);

function add(e: MouseEvent) {
  const { px, py } = pos(e);
  props.preset.filters.push({
    type: "peaking",
    freq: roundF(fx(px)),
    gain_db: Math.round(clamp(dy(py), -15, 15) * 10) / 10,
    q: 1,
    enabled: true,
  });
  selected.value = props.preset.filters.length - 1;
  emit("apply");
}
function reset(i: number) {
  props.preset.filters[i].gain_db = 0;
  emit("apply");
}
function wheel(e: WheelEvent, i: number) {
  const b = props.preset.filters[i];
  selected.value = i;
  b.q = Math.round(clamp(b.q * (e.deltaY < 0 ? 1.12 : 1 / 1.12), 0.1, 20) * 100) / 100;
  emit("apply");
}
function key(e: KeyboardEvent, i: number) {
  const b = props.preset.filters[i];
  const k = e.key;
  if (k === "Delete" || k === "Backspace") {
    props.preset.filters.splice(i, 1);
    selected.value = -1;
  } else if (k === "ArrowUp" || k === "ArrowDown") {
    if (hasGain(b.type)) b.gain_db = Math.round(clamp(b.gain_db + (k === "ArrowUp" ? 0.5 : -0.5), -15, 15) * 10) / 10;
  } else if (k === "ArrowLeft" || k === "ArrowRight") {
    b.freq = roundF(clamp(b.freq * (k === "ArrowRight" ? 1.03 : 1 / 1.03), FMIN, FMAX));
  } else return;
  e.preventDefault();
  emit("apply");
}
</script>

<template>
  <div>
    <svg
      ref="svg"
      :viewBox="`0 0 ${W} ${H}`"
      :height="H"
      class="block w-full touch-none rounded-app bg-app-panel transition-opacity"
      :class="{ 'opacity-40': dimmed }"
      @pointermove="move"
      @pointerup="up"
      @pointercancel="up"
      @dblclick="add"
    >
      <g class="text-app-border" stroke="currentColor">
        <line v-for="f in GRID" :key="f" :x1="x(f)" :x2="x(f)" y1="0" :y2="H" stroke-opacity="0.5" />
        <line v-for="d in [-12, -6, 6, 12]" :key="d" x1="0" :x2="W" :y1="y(d)" :y2="y(d)" stroke-opacity="0.5" />
        <line x1="0" :x2="W" :y1="y(0)" :y2="y(0)" />
      </g>
      <g class="text-app-text-muted" fill="currentColor" font-size="10">
        <text v-for="f in GRID" :key="f" :x="x(f) + 3" :y="H - 5">{{ label(f) }}</text>
        <text v-for="d in [-12, -6, 6, 12]" :key="d" x="4" :y="y(d) - 3">{{ d > 0 ? `+${d}` : d }} dB</text>
      </g>
      <path v-if="fix" :d="line(fix)" class="text-app-text-muted" fill="none" stroke="currentColor" stroke-width="1.5" stroke-dasharray="4 4" />
      <path :d="`${line(total)}L${W},${y(0)}L0,${y(0)}Z`" class="text-app-accent-soft" fill="currentColor" />
      <path :d="line(total)" class="text-app-accent" fill="none" stroke="currentColor" stroke-width="2" />
      <g
        v-for="(b, i) in preset.filters"
        :key="i"
        class="cursor-grab outline-none"
        :class="b.enabled ? 'text-app-accent' : 'text-app-border'"
        tabindex="0"
        role="slider"
        :aria-label="`Banda ${i + 1}`"
        :aria-valuenow="b.gain_db"
        :aria-valuetext="`${b.freq} Hz, ${b.gain_db} dB, Q ${b.q}`"
        @pointerdown.stop="down($event, i)"
        @dblclick.stop="reset(i)"
        @wheel.prevent="wheel($event, i)"
        @keydown="key($event, i)"
        @focus="selected = i"
      >
        <circle :cx="x(clamp(b.freq, FMIN, FMAX))" :cy="pointY(b)" r="16" fill="transparent" />
        <circle :cx="x(clamp(b.freq, FMIN, FMAX))" :cy="pointY(b)" :r="selected === i ? 10 : 8" fill="currentColor" class="point" />
        <text :x="x(clamp(b.freq, FMIN, FMAX))" :y="pointY(b) + 3.5" text-anchor="middle" font-size="10" font-weight="700" class="num">{{ i + 1 }}</text>
      </g>
    </svg>
    <p class="mt-2 flex flex-wrap justify-between gap-x-4 text-xs text-app-text-muted">
      <span>Arraste os pontos · roda do mouse muda o Q · duplo clique cria uma banda, ou zera a do ponto<template v-if="fix"> · tracejado: correção do fone</template></span>
      <span v-if="peak > 0.05" class="text-app-danger">Pico de +{{ peak.toFixed(1) }} dB: baixe a pré-amplificação para o limiter não atuar</span>
    </p>
  </div>
</template>

<style scoped>
.point {
  stroke: var(--app-panel);
  stroke-width: 2;
}
.num {
  fill: var(--app-on-accent);
  pointer-events: none;
}
</style>
