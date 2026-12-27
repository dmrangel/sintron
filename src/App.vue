<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import logo from "../src-tauri/icons/icon.svg";
import EqPage from "./components/EqPage.vue";
import Icon from "./components/Icon.vue";
import PlayerBar from "./components/PlayerBar.vue";
import ProfileMenu from "./components/ProfileMenu.vue";
import SetupCard from "./components/SetupCard.vue";
import VisualizerPanel from "./components/VisualizerPanel.vue";
import { startAdaptive } from "./adaptive";
import { copyNotice } from "./copies";
import { recording } from "./desktop";
import { attempt, back, forget, go, loadProfile, nav, notify, profile, routeKey, toast, type Route } from "./library";
import ArtistPage from "./pages/ArtistPage.vue";
import ArtistSongsPage from "./pages/ArtistSongsPage.vue";
import CollectionPage from "./pages/CollectionPage.vue";
import GridPage from "./pages/GridPage.vue";
import HomePage from "./pages/HomePage.vue";
import QueuePage from "./pages/QueuePage.vue";
import SearchPage from "./pages/SearchPage.vue";
import SettingsPage from "./pages/SettingsPage.vue";
import { api, player, startListening, waitingApp, type Status } from "./player";
import { expanded, shown } from "./visualizer";

const status = ref<Status | null>(null);
const relogging = ref(false);
const route = computed<Route>(() => nav.stack[nav.stack.length - 1]);
const LINKS: { r: Route; icon: string; label: string }[] = [
  { r: { name: "home" }, icon: "home", label: "Início" },
  { r: { name: "search" }, icon: "search", label: "Buscar" },
  { r: { name: "liked" }, icon: "heart", label: "Curtidas" },
  { r: { name: "playlists" }, icon: "list", label: "Playlists" },
  { r: { name: "albums" }, icon: "disc", label: "Álbuns" },
  { r: { name: "queue" }, icon: "queue", label: "Fila" },
];

const APP_LINKS: typeof LINKS = [
  { r: { name: "eq" }, icon: "eq", label: "Equalizador" },
  { r: { name: "settings" }, icon: "gear", label: "Configurações" },
];

async function refresh() {
  status.value = await api.status();
  // Sem Premium não há biblioteca: o app abre no equalizador.
  if (appMode.value) player.state ??= waitingApp();
  if (appMode.value && !APP_LINKS.some((l) => l.r.name === route.value.name)) nav.stack = [{ name: "eq" }];
}
async function leaveAppMode() {
  if (!(await attempt(() => api.setAppMode(false)))) return;
  player.state = null;
  nav.stack = [{ name: "home" }];
  await refresh();
}

function onKey(e: KeyboardEvent) {
  if (recording.value) return;
  // Espaço é sempre tocar/pausar, mesmo com um botão em foco (o Enter continua acionando o botão).
  // A exceção é campo de texto. Só checkbox não aceita Enter, então ele também aceita (abaixo).
  const el = e.target as HTMLInputElement;
  const typing = el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && /^(text|search|number)$/.test(el.type));
  if (e.ctrlKey && e.key.toLowerCase() === "k") {
    e.preventDefault();
    // Sem login ou sem Premium não há onde buscar.
    if (!loggedIn.value || appMode.value) return;
    expanded.value = false;
    go({ name: "search" });
  } else if (e.altKey && e.key === "ArrowLeft") {
    e.preventDefault();
    back();
  } else if (e.key === "Enter" && el.type === "checkbox") {
    e.preventDefault();
    el.click();
  } else if (e.code === "Space" && !typing) {
    e.preventDefault();
    if (player.state?.track && !e.repeat) attempt(player.state.paused ? api.resume : api.pause);
  }
}
// Botão "voltar" do mouse.
const onMouse = (e: MouseEvent) => e.button === 3 && back();

let stopAdaptive = () => {};
onMounted(async () => {
  startListening(() => {
    notify("sua sessão no Spotify expirou; entre de novo", true);
  });
  stopAdaptive = startAdaptive();
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("mouseup", onMouse);
  await refresh();
});
onUnmounted(() => {
  stopAdaptive();
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("mouseup", onMouse);
});

const ready = computed(() => player.state?.ready ?? !!status.value?.device_ready);
const appMode = computed(() => !!status.value?.app_mode);
const loggedIn = computed(() => !!status.value?.client_id && !!status.value?.logged_in);

// O aviso é da tela que está aberta. "sync": antes de a nova tela começar a carregar.
watch(route, () => (copyNotice.value = null), { flush: "sync" });
const copyDate = computed(() => copyNotice.value && new Date(copyNotice.value.at).toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" }));

watch(() => loggedIn.value && !appMode.value, (on) => (on ? loadProfile() : (profile.value = null)));

// Sessão vencida (6 meses): o backend já descartou o login; volta para a tela de entrada.
watch(toast, (t) => t?.error && t.text.includes("sessão") && refresh());

async function relogin() {
  relogging.value = true;
  if (await attempt(api.login, "Permissões atualizadas")) {
    forget();
    nav.stack = [{ name: "home" }];
    version.value++;
  }
  relogging.value = false;
  await refresh();
}
const version = ref(0);

async function logout() {
  await api.logout();
  player.state = null;
  forget();
  nav.stack = [{ name: "home" }];
  await refresh();
}
</script>

<template>
  <div v-if="status" class="flex h-full flex-col">
    <SetupCard v-if="!loggedIn && !appMode" :status="status" @changed="refresh" />

    <template v-else>
      <div class="flex min-h-0 flex-1">
        <aside class="flex w-52 shrink-0 flex-col gap-1 overflow-y-auto border-r border-app-border bg-app-panel p-3">
          <span class="mb-3 flex shrink-0 items-center gap-2 px-2 text-lg font-bold text-app-text-strong"><img :src="logo" class="h-7 w-7" alt="" /> Sintron</span>
          <button
            v-for="l in appMode ? APP_LINKS : LINKS"
            :key="l.label"
            class="flex shrink-0 items-center gap-3 rounded-app px-3 py-2 text-left font-medium"
            :class="route.name === l.r.name ? 'bg-app-accent-soft text-app-accent' : 'text-app-text hover:bg-app-card'"
            @click="go(l.r)"
          >
            <Icon :name="l.icon" /> {{ l.label }}
          </button>
          <div class="mt-auto" />
          <VisualizerPanel v-if="shown" />
          <div class="mt-1 flex shrink-0 items-center gap-2 px-2 text-xs text-app-text-muted">
            <span class="h-2 w-2 rounded-full" :class="ready ? 'bg-app-accent' : 'bg-app-danger'" />
            {{ appMode ? (ready ? "Spotify aberto" : "Abra o aplicativo do Spotify") : ready ? "Player conectado" : "Conectando o player…" }}
          </div>
          <button v-if="appMode" class="mt-1 shrink-0 rounded-app bg-app-card px-2 py-1.5 text-xs text-app-text-strong hover:bg-app-card-raised" @click="leaveAppMode">
            Entrar com Premium
          </button>
          <button
            v-if="!appMode && ready && !player.state?.active"
            class="mt-1 shrink-0 rounded-app bg-app-card px-2 py-1.5 text-xs text-app-text-strong hover:bg-app-card-raised"
            @click="attempt(api.transferHere, 'Reprodução trazida para o Sintron')"
          >
            Trazer a reprodução para cá
          </button>
        </aside>

        <div class="flex min-w-0 flex-1 flex-col">
        <!-- Fora da área que rola: continua à mão no meio de uma lista longa. -->
        <div class="flex items-center px-6 pt-3 pb-1">
          <button
            v-if="route.name !== 'home' && nav.stack.length > 1"
            class="flex h-8 w-8 items-center justify-center rounded-full bg-app-card text-app-text-strong hover:bg-app-card-raised"
            title="Voltar (Alt+←)"
            aria-label="Voltar"
            @click="back"
          >
            <Icon name="back" />
          </button>
          <ProfileMenu v-if="!appMode" class="ml-auto" @logout="logout" />
        </div>
        <main class="min-h-0 flex-1 overflow-y-auto px-6 pt-2 pb-6" :key="routeKey(route) + version">
          <div v-if="status.needs_relogin" class="mb-4 flex items-center gap-3 rounded-app bg-app-accent-soft p-3 text-sm text-app-text-strong">
            <span class="flex-1">Entre de novo no Spotify para liberar curtir músicas, tocadas recentemente e mais ouvidas.</span>
            <button class="rounded-app bg-app-accent px-3 py-1 font-semibold text-app-on-accent disabled:opacity-50" :disabled="relogging" @click="relogin">
              {{ relogging ? "Aguardando o navegador…" : "Entrar de novo" }}
            </button>
          </div>
          <p v-if="copyNotice" role="note" class="mb-4 rounded-app bg-app-card px-3 py-2 text-xs text-app-text-muted">
            Mostrando o que foi guardado em {{ copyDate }}: {{ copyNotice.why }}.
          </p>
          <HomePage v-if="route.name === 'home'" />
          <SearchPage v-else-if="route.name === 'search'" />
          <CollectionPage v-else-if="route.name === 'liked' || route.name === 'playlist' || route.name === 'album'" :route="route" />
          <GridPage v-else-if="route.name === 'playlists' || route.name === 'albums'" :kind="route.name" />
          <ArtistPage v-else-if="route.name === 'artist'" :id="route.id" />
          <ArtistSongsPage v-else-if="route.name === 'artist-songs'" :id="route.id" :artist="route.artist" />
          <QueuePage v-else-if="route.name === 'queue'" />
          <EqPage v-else-if="route.name === 'eq'" />
          <SettingsPage v-else />
        </main>
        </div>
      </div>

      <PlayerBar @error="notify($event, true)" />
    </template>

    <div
      v-if="toast"
      role="status"
      class="fixed bottom-28 left-1/2 z-40 max-w-lg -translate-x-1/2 rounded-app border border-app-border bg-app-card-raised px-4 py-2 text-sm shadow-lg"
      :class="toast.error ? 'text-app-danger' : 'text-app-text-strong'"
    >
      {{ toast.text }}
    </div>
  </div>
</template>
