<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { dsp, dspState } from "../dsp";
import { api, type Status } from "../player";
import CableInstall from "./CableInstall.vue";

const props = defineProps<{ status: Status }>();
const emit = defineEmits<{ changed: [] }>();

const clientId = ref(props.status.client_id ?? "");
/** Client ID errado ou apagado no Spotify: sem isto não havia como voltar e trocar. */
const editing = ref(false);
const busy = ref(false);
const copied = ref(false);
const found = ref(false);
const error = ref("");
const creating = computed(() => !props.status.client_id || editing.value);

// O cabo é opcional para tocar: a etapa só aparece se faltar ao abrir a tela.
const needsCable = ref(false);
onMounted(async () => {
  window.addEventListener("focus", readCopied);
  needsCable.value = (await dsp.cableInstalled().catch(() => null)) === false;
});
onUnmounted(() => window.removeEventListener("focus", readCopied));

// Só olha o que foi copiado depois que a pessoa abriu o painel, ao voltar para esta janela.
const opened = ref(false);
async function readCopied() {
  if (!opened.value || !creating.value || busy.value) return;
  const id = await api.copiedClientId().catch(() => null);
  if (!id || id === clientId.value) return;
  clientId.value = id;
  found.value = true;
}

async function openDashboard() {
  error.value = "";
  try {
    await api.openSpotifyDashboard();
    opened.value = true;
  } catch (e) {
    error.value = String(e);
  }
}
async function copyRedirect() {
  try {
    await navigator.clipboard.writeText(props.status.redirect_uri);
    copied.value = true;
  } catch {
    error.value = "não consegui copiar; selecione o endereço e use Ctrl+C";
  }
}

async function saveClientId() {
  error.value = "";
  try {
    await api.setClientId(clientId.value);
    editing.value = false;
    emit("changed");
  } catch (e) {
    error.value = String(e);
    return;
  }
  await login();
}

async function useApp() {
  try {
    await api.setAppMode(true);
    emit("changed");
  } catch (e) {
    error.value = String(e);
  }
}

// Um login novo encerra o anterior no backend; a resposta do que foi trocado não interessa mais.
let attempt = 0;
async function login() {
  const mine = ++attempt;
  error.value = "";
  busy.value = true;
  try {
    await api.login();
    emit("changed");
  } catch (e) {
    if (mine === attempt) error.value = String(e);
  } finally {
    if (mine === attempt) busy.value = false;
  }
}
function changeId() {
  attempt++;
  busy.value = found.value = false;
  opened.value = editing.value = true;
  error.value = "";
}
</script>

<template>
  <div class="min-h-0 flex-1 overflow-y-auto p-6">
    <div class="mx-auto max-w-xl rounded-app-lg bg-app-card p-6 shadow-lg">
      <h1 class="mb-4 text-xl font-bold text-app-text-strong">Bem-vindo ao Sintron</h1>

      <section v-if="needsCable" class="mb-5 border-b border-app-border pb-5">
        <h2 class="mb-1 font-semibold text-app-text-strong">Equalizador</h2>
        <p v-if="!dspState.cable" class="mb-3 text-sm">O equalizador precisa do VB-CABLE. Você pode instalar agora ou depois: sem ele a música toca, mas sem os efeitos.</p>
        <CableInstall />
      </section>

      <template v-if="creating">
        <h2 class="mb-1 font-semibold text-app-text-strong">Conectar ao Spotify Premium</h2>
        <p class="mb-3 text-sm">O Spotify pede que cada pessoa crie a própria chave de acesso. É grátis e só se faz uma vez.</p>
        <ol class="flex list-decimal flex-col gap-3 pl-5 text-sm">
          <li>
            Abra o painel do Spotify e entre com a sua conta.
            <button class="mt-1 block rounded-app bg-app-card-raised px-3 py-1.5 font-semibold text-app-text-strong" @click="openDashboard">Abrir o painel</button>
          </li>
          <li>
            Em <b class="text-app-text-strong">App name</b> e <b class="text-app-text-strong">App description</b>, escreva o que quiser. Em
            <b class="text-app-text-strong">Redirect URI</b>, cole este endereço:
            <span class="mt-1 flex items-center gap-2">
              <code class="rounded-app-sm bg-app-card-raised px-2 py-1 text-app-text-strong select-text">{{ status.redirect_uri }}</code>
              <button class="rounded-app bg-app-card-raised px-3 py-1 font-semibold text-app-text-strong" @click="copyRedirect">{{ copied ? "Copiado" : "Copiar" }}</button>
            </span>
            <span class="mt-1 block text-app-text-muted">Se aparecer uma lista de APIs, marque Web API e Web Playback SDK. Aceite os termos e clique em Save.</span>
          </li>
          <li>
            Copie o <b class="text-app-text-strong">Client ID</b> que aparece e volte para cá: ele entra sozinho. Não use o Client secret.
            <span class="mt-1 flex gap-2">
              <input
                v-model="clientId"
                type="text"
                aria-label="Client ID"
                placeholder="Client ID (32 caracteres)"
                class="min-w-0 flex-1 rounded-app border border-app-border bg-app-panel px-3 py-2 text-app-text-strong outline-none focus:border-app-accent"
                @input="found = false"
                @keydown.enter="saveClientId"
              />
              <button class="rounded-app bg-app-accent px-4 py-2 font-semibold text-app-on-accent disabled:opacity-50" :disabled="!clientId.trim()" @click="saveClientId">Entrar</button>
            </span>
            <span v-if="found" role="status" class="mt-1 block text-app-accent">Peguei o que você copiou. Confira se é o Client ID e clique em Entrar.</span>
          </li>
        </ol>
      </template>

      <template v-else>
        <p class="mb-4 text-sm">Entre com a sua conta Spotify Premium. O login abre no navegador.</p>
        <button
          class="w-full rounded-app bg-app-accent px-4 py-2 font-semibold text-app-on-accent disabled:opacity-50"
          :disabled="busy"
          @click="login"
        >
          {{ busy ? "Aguardando o navegador..." : "Entrar com o Spotify" }}
        </button>
        <p v-if="busy" class="mt-3 text-sm text-app-text-muted">O navegador mostrou um erro de "client" ou "redirect"? Confira o Client ID e o endereço no painel do Spotify.</p>
        <button class="mt-3 text-sm text-app-text-muted hover:text-app-text-strong" @click="changeId">Trocar o Client ID</button>
      </template>

      <p v-if="error" class="mt-3 text-sm text-app-danger">{{ error }}</p>

      <div class="mt-5 border-t border-app-border pt-4 text-sm">
        <p class="mb-3 text-app-text-muted">
          Sem Premium? O aplicativo do Spotify toca, com os anúncios da conta grátis, e o Sintron cuida do som e dos controles. Enquanto isso, o som do Spotify só sai com o Sintron aberto.
        </p>
        <button class="w-full rounded-app bg-app-card-raised px-4 py-2 font-semibold text-app-text-strong" @click="useApp">Usar com o aplicativo do Spotify</button>
      </div>
    </div>
  </div>
</template>
