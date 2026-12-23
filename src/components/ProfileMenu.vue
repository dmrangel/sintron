<script setup lang="ts">
// Foto do perfil do Spotify no canto superior direito, com as opções da conta.
import { onMounted, onUnmounted, ref } from "vue";
import { go, profile } from "../library";
import Icon from "./Icon.vue";

const emit = defineEmits<{ logout: [] }>();
const root = ref<HTMLElement>();
const opened = ref(false);
const outside = (e: Event) => !root.value?.contains(e.target as Node) && (opened.value = false);
onMounted(() => window.addEventListener("pointerdown", outside));
onUnmounted(() => window.removeEventListener("pointerdown", outside));

function settings() {
  opened.value = false;
  go({ name: "settings" });
}
</script>

<template>
  <div ref="root" class="relative" @keydown.esc="opened = false" @focusout="$event.relatedTarget && !root?.contains($event.relatedTarget as Node) && (opened = false)">
    <button
      class="flex h-9 w-9 items-center justify-center overflow-hidden rounded-full bg-app-card text-app-text-strong ring-app-accent hover:ring-2"
      :class="{ 'ring-2': opened }"
      :title="profile?.name ?? 'Sua conta'"
      aria-label="Sua conta"
      aria-haspopup="true"
      :aria-expanded="opened"
      @click="opened = !opened"
    >
      <img v-if="profile?.image" :src="profile.image" class="h-full w-full object-cover" alt="" />
      <Icon v-else name="user" />
    </button>
    <div v-if="opened" class="absolute top-11 right-0 z-10 w-60 rounded-app border border-app-border bg-app-card-raised p-1.5 shadow-lg">
      <div class="px-3 py-2">
        <div class="truncate font-semibold text-app-text-strong">{{ profile?.name ?? "Sua conta" }}</div>
        <div class="text-xs text-app-text-muted">Conectado ao Spotify</div>
      </div>
      <hr class="my-1 border-app-border" />
      <button class="flex w-full items-center gap-3 rounded-app-sm px-3 py-2 text-left hover:bg-app-card" @click="settings"><Icon name="gear" /> Configurações</button>
      <button class="flex w-full items-center gap-3 rounded-app-sm px-3 py-2 text-left text-app-danger hover:bg-app-card" @click="emit('logout')"><Icon name="logout" /> Sair da conta</button>
    </div>
  </div>
</template>
