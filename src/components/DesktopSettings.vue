<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { ACTIONS, desktop, recording, shortcutLabel, shortcutOf, type DesktopSettings } from "../desktop";
import { attempt } from "../library";

const s = ref<DesktopSettings | null>(null);
const refused = ref(0);
const load = () => attempt(async () => (s.value = await desktop.get()));
onMounted(load);

async function save(change: (next: DesktopSettings) => void) {
  const next: DesktopSettings = JSON.parse(JSON.stringify(s.value));
  change(next);
  // Recusado: volta ao que está valendo. A chave refaz a tela, porque a caixa já mudou com o clique.
  if (await attempt(async () => (s.value = await desktop.set(next)))) return;
  await load();
  refused.value++;
}

function record(id: string) {
  recording.value = id;
  desktop.recording(true);
}
function stop() {
  if (!recording.value) return;
  recording.value = null;
  desktop.recording(false);
}
async function onKey(e: KeyboardEvent) {
  const id = recording.value;
  if (!id) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key === "Escape") return stop();
  const keys = e.key === "Delete" || e.key === "Backspace" ? "" : shortcutOf(e);
  if (keys === null) return;
  recording.value = null;
  await save((n) => (n.shortcuts.keys[id] = keys));
}
onMounted(() => window.addEventListener("keydown", onKey, true));
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  stop();
});
</script>

<template>
  <section v-if="s" :key="refused" class="mb-4 rounded-app-lg bg-app-card p-5">
    <h2 class="mb-3 font-semibold text-app-text-strong">Windows</h2>
    <label class="flex items-start gap-3 py-1.5">
      <input type="checkbox" class="mt-1 accent-app-accent" :checked="!s.quit_on_close" @change="save((n) => (n.quit_on_close = !n.quit_on_close))" />
      <span>
        <span class="block text-app-text-strong">Continuar tocando ao fechar a janela</span>
        <span class="block text-sm text-app-text-muted">O Sintron fica na bandeja, perto do relógio. Para encerrar, clique nele com o botão direito e escolha Sair.</span>
      </span>
    </label>
    <label class="flex items-start gap-3 py-1.5">
      <input type="checkbox" class="mt-1 accent-app-accent" :checked="s.autostart" @change="save((n) => (n.autostart = !n.autostart))" />
      <span>
        <span class="block text-app-text-strong">Abrir com o Windows</span>
        <span class="block text-sm text-app-text-muted">Abre direto na bandeja, sem mostrar a janela.</span>
      </span>
    </label>
    <label class="flex items-start gap-3 py-1.5">
      <input type="checkbox" class="mt-1 accent-app-accent" :checked="s.shortcuts.enabled" @change="save((n) => (n.shortcuts.enabled = !n.shortcuts.enabled))" />
      <span>
        <span class="block text-app-text-strong">Atalhos globais</span>
        <span class="block text-sm text-app-text-muted">Funcionam em qualquer programa. As teclas de mídia do teclado já funcionam sem isto.</span>
      </span>
    </label>
    <ul v-if="s.shortcuts.enabled" class="mt-2 ml-7 max-w-lg">
      <li v-for="[id, label] in ACTIONS" :key="id" class="flex items-center gap-3 py-1">
        <span class="flex-1">{{ label }}</span>
        <span v-if="s.errors[id]" class="text-sm text-app-danger" role="alert">{{ s.errors[id] }}</span>
        <button
          class="w-48 rounded-app border bg-app-panel px-3 py-1.5 text-center text-sm font-medium"
          :class="recording === id ? 'border-app-accent text-app-accent' : 'border-app-border text-app-text-strong hover:bg-app-card-raised'"
          :aria-label="`Mudar o atalho: ${label}`"
          @click="record(id)"
          @blur="stop"
        >
          {{ recording === id ? "Aperte as teclas…" : s.shortcuts.keys[id] ? shortcutLabel(s.shortcuts.keys[id]) : "Nenhum" }}
        </button>
      </li>
      <li class="pt-1 text-sm text-app-text-muted">Clique num atalho e aperte as teclas novas. Delete tira o atalho e Esc cancela.</li>
    </ul>
  </section>
</template>
