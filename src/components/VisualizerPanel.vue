<script setup lang="ts">
// Janelinha do visualizador na barra lateral. A seta abre a mesma imagem no espaço todo acima do player.
import { listen } from "@tauri-apps/api/event";
import { onMounted, onUnmounted, ref, watch } from "vue";
import { paletteVersion } from "../adaptive";
import { nav } from "../library";
import { Scene, setFps, style, STYLES, type Colors, type Frame } from "../visualizer";
import Icon from "./Icon.vue";

const big = ref(false);
const box = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
const scene = new Scene();
let ctx: CanvasRenderingContext2D | null = null;
let colors: Colors = { bg: "", a: "", b: "" };
let last = 0;
let stop: (() => void) | undefined;
let gone = false;
let sizes: ResizeObserver | undefined;

function readColors() {
  if (!canvas.value) return;
  const css = getComputedStyle(canvas.value);
  const get = (n: string) => css.getPropertyValue(n).trim();
  colors = { bg: get("--app-vis-bg"), a: get("--app-vis-a"), b: get("--app-vis-b") };
}
const redraw = () => ctx && scene.draw(ctx, style.value, colors);

function onFrame(f: Frame) {
  const now = performance.now();
  scene.feed(f, (now - last) / 1000);
  last = now;
  redraw();
}

function fit() {
  const [el, c] = [box.value, canvas.value];
  if (!el || !c) return;
  // Tela grande: até 1280 px de largura, para não pesar.
  const scale = Math.min(window.devicePixelRatio || 1, 1280 / Math.max(el.clientWidth, 1));
  const [w, h] = [Math.round(el.clientWidth * scale), Math.round(el.clientHeight * scale)];
  if (c.width === w && c.height === h) return;
  [c.width, c.height] = [w, h];
  redraw();
}

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && big.value) big.value = false;
}

onMounted(async () => {
  ctx = canvas.value!.getContext("2d");
  readColors();
  sizes = new ResizeObserver(fit);
  sizes.observe(box.value!);
  window.addEventListener("keydown", onKey);
  const off = await listen<Frame>("spectrum", (e) => onFrame(e.payload));
  if (gone) return off();
  stop = off;
  await setFps(big.value ? 60 : 30).catch(() => {});
});
onUnmounted(() => {
  gone = true;
  stop?.();
  sizes?.disconnect();
  window.removeEventListener("keydown", onKey);
  setFps(0).catch(() => {});
});

watch(big, (on) => setFps(on ? 60 : 30).catch(() => {}));
watch([style, paletteVersion], () => (readColors(), redraw()), { flush: "post" });
// Ir para outra tela (o botão EQ continua à mão) mostra a tela.
watch(() => nav.stack[nav.stack.length - 1], () => (big.value = false));
</script>

<template>
  <!-- A altura vem da sobra da barra lateral; aberta, cobre tudo menos o player. -->
  <section
    aria-label="Visualizador"
    :class="[`vis-${style}`, big ? 'fixed inset-x-0 top-0 bottom-24 z-30' : 'relative max-h-32 min-h-16 flex-1 overflow-hidden rounded-app border border-app-border']"
    class="group bg-app-vis-bg text-app-vis-b"
  >
    <div ref="box" class="absolute inset-0" @dblclick="big = !big"><canvas ref="canvas" class="h-full w-full" /></div>
    <button
      class="absolute top-1.5 right-1.5 flex h-7 w-7 items-center justify-center rounded-full bg-app-vis-bg/70 hover:bg-app-vis-bg"
      :title="big ? 'Diminuir (Esc)' : 'Expandir o visualizador'"
      :aria-label="big ? 'Diminuir o visualizador' : 'Expandir o visualizador'"
      :aria-expanded="big"
      @click="big = !big"
    >
      <Icon :name="big ? 'collapse' : 'expand'" />
    </button>
    <div v-if="big" role="group" aria-label="Tema do visualizador" class="absolute bottom-4 left-1/2 flex -translate-x-1/2 gap-1 rounded-full bg-app-vis-bg/90 p-1 text-sm">
      <button
        v-for="s in STYLES"
        :key="s.id"
        class="rounded-full px-3 py-1 whitespace-nowrap"
        :class="style === s.id ? 'bg-app-vis-b font-semibold text-app-vis-bg' : 'hover:bg-app-vis-bg'"
        :aria-pressed="style === s.id"
        @click="style = s.id"
      >
        {{ s.label }}
      </button>
    </div>
  </section>
</template>
