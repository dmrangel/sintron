<script setup lang="ts">
// Janelinha do visualizador na barra lateral. A seta abre a mesma imagem no espaço todo acima do player.
import { listen } from "@tauri-apps/api/event";
import { onMounted, onUnmounted, ref, watch } from "vue";
import { paletteVersion, sceneColors } from "../adaptive";
import { nav } from "../library";
import { Light } from "../light";
import { expanded as big, rgb, Scene, setFps, style, STYLES, type Colors, type Frame } from "../visualizer";
import Icon from "./Icon.vue";

const box = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
const scene = new Scene();
let light: Light | null = null;
/** Sem WebGL2 nesta máquina. */
const unsupported = ref(false);
const colors = ref<Colors>({ bg: "#000000", a: "#ffffff", b: "#ffffff" });
let last = 0;
let stop: (() => void) | undefined;
let gone = false;
let sizes: ResizeObserver | undefined;

function readColors() {
  const css = getComputedStyle(document.documentElement);
  // Sem folha de estilo (testes), ficam as cores iniciais.
  if (css.getPropertyValue("--surface-1")) colors.value = sceneColors((n) => css.getPropertyValue(n).trim());
}
function redraw() {
  if (!light?.begin()) return;
  scene.draw(light, style.value, rgb(colors.value.a), rgb(colors.value.b));
  light.end(rgb(colors.value.bg), scene.beat);
}

// Desenha no ritmo da tela enquanto chega som, para o movimento ser liso; sem som, para sozinho.
let heard = 0;
let loop = 0;
function onFrame(f: Frame) {
  scene.feed(f);
  heard = performance.now();
  loop ||= requestAnimationFrame(tick);
}
function tick(now: number) {
  loop = performance.now() - heard < 400 ? requestAnimationFrame(tick) : 0;
  // Janelinha: 30 quadros por segundo. Aberto: 60, mesmo em tela de 120 Hz ou mais.
  if (now - last < (big.value ? 14 : 30)) return;
  scene.step((now - last) / 1000);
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
  light = new Light(canvas.value!);
  unsupported.value = !light.works;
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
  big.value = false;
  cancelAnimationFrame(loop);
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
  <!-- A altura vem da sobra da barra lateral; aberta, cobre as telas, mas não o player nem os menus dele (z-20). -->
  <section
    aria-label="Visualizador"
    :style="{ '--app-vis-bg': colors.bg, '--app-vis-b': colors.b }"
    :class="[big ? 'fixed inset-x-0 top-0 bottom-24 z-15' : 'relative max-h-32 min-h-16 flex-1 overflow-hidden rounded-app border border-app-border']"
    class="group bg-app-vis-bg text-app-vis-b"
  >
    <div ref="box" class="absolute inset-0" @dblclick="big = !big"><canvas ref="canvas" class="h-full w-full" /></div>
    <p v-if="unsupported" class="relative p-3 text-xs">O visualizador precisa da aceleração de vídeo, que não está disponível aqui.</p>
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
