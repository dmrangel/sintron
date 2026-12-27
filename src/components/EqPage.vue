<script lang="ts">
// Fora do componente: ao voltar para o equalizador, a seção aberta é a mesma.
const tab = ref<"eq" | "fix" | "space" | "tone" | "master" | "output">("eq");
</script>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { dsp, dspState, EQ_CURVES, eqCurve, FILTER_LABELS, hasGain, HEADPHONES, typed, type Band, type DspStatus, type EqTarget, type FilterType, type Preset } from "../dsp";
import { player } from "../player";
import CableInstall from "./CableInstall.vue";
import EqCurve from "./EqCurve.vue";
import MasterEffects from "./MasterEffects.vue";
import OtherEffects from "./OtherEffects.vue";
import SpatialEffects from "./SpatialEffects.vue";
import ToneEffects from "./ToneEffects.vue";

const enabled = computed(() => dspState.enabled);
const preset = ref<Preset | null>(null);
const presets = ref<string[]>([]);
const status = ref<DspStatus | null>(null);
const selected = ref(-1);
const error = ref("");
const info = ref("");
const autoeqText = ref("");
const autoeqName = ref("");
const showAutoeq = ref(false);

/** Saiu da tela: quem ainda espera resposta não pode agendar outra volta. */
let gone = false;

onMounted(async () => {
  try {
    const s = await dsp.get();
    preset.value = s.preset;
    presets.value = await dsp.presetList();
    if (presets.value.includes(s.preset.name)) remember(await dsp.presetLoad(s.preset.name));
  } catch (e) {
    error.value = String(e);
  }
  poll();
});

/** O preset salvo de onde veio o atual: diz se algo mudou desde então. */
const saved = ref({ name: "", json: "" });
const remember = (p: Preset) => (saved.value = { name: p.name, json: JSON.stringify(p) });
const isSaved = computed(() => !!preset.value && saved.value.name === preset.value.name && presets.value.includes(saved.value.name));
const modified = computed(() => isSaved.value && JSON.stringify(preset.value) !== saved.value.json);

// Estado do CamillaDSP a cada 500 ms (nível de sinal, clipping, erros).
let pollTimer = 0;
let silentSince: number | null = null;
const routingProblem = ref(false);
async function poll() {
  try {
    status.value = await dsp.status();
  } catch {
    status.value = null;
  }
  // Aviso de roteamento: tocando há > 4 s e nada chegando no cabo.
  const playing = player.state?.active && !player.state.paused;
  const silent = (status.value?.capture_rms ?? [-1000]).every((v) => v < -90);
  if (playing && silent) silentSince ??= Date.now();
  else silentSince = null;
  routingProblem.value = silentSince !== null && Date.now() - silentSince > 4000;
  if (!gone) pollTimer = window.setTimeout(poll, 500);
}
onUnmounted(() => {
  gone = true;
  clearTimeout(pollTimer);
});

const level = (rms: number[] | null | undefined) => Math.max(-60, Math.max(...(rms ?? [-1000])));

// Aplica ao vivo com intervalo mínimo (o CamillaDSP limita a taxa de SetConfigJson).
let applyTimer = 0;
let applying = false;
let pending = false;
function apply() {
  clearTimeout(applyTimer);
  applyTimer = window.setTimeout(async () => {
    if (!preset.value) return;
    if (applying) {
      pending = true;
      return;
    }
    applying = true;
    try {
      await dsp.setPreset(JSON.parse(JSON.stringify(preset.value)));
      error.value = "";
    } catch (e) {
      error.value = String(e);
    } finally {
      applying = false;
      if (pending) {
        pending = false;
        apply();
      }
    }
  }, 60);
}

async function toggleEnabled() {
  try {
    await dsp.setEnabled(!enabled.value);
    error.value = "";
  } catch (e) {
    error.value = String(e);
    // O pedido pode ter sido guardado mesmo sem o CamillaDSP responder: o botão mostra o que vale.
    await dsp.get().catch(() => {});
  }
}

function addBand() {
  preset.value?.filters.push({ type: "peaking", freq: 1000, gain_db: 0, q: 1, enabled: true });
  apply();
}
function removeBand(i: number) {
  preset.value?.filters.splice(i, 1);
  selected.value = -1;
  apply();
}
function setType(b: Band, t: string) {
  b.type = t as FilterType;
  apply();
}

async function importAutoeq() {
  error.value = "";
  try {
    const name = autoeqName.value.trim() || "AutoEQ";
    preset.value!.correction = await dsp.parseAutoeq(name, autoeqText.value);
    showAutoeq.value = false;
    autoeqText.value = autoeqName.value = "";
    info.value = `Correção "${name}" importada (${preset.value!.correction.filters.length} filtros)`;
    apply();
  } catch (e) {
    error.value = String(e);
  }
}
async function loadAutoeqFile(e: Event) {
  const file = (e.target as HTMLInputElement).files?.[0];
  if (!file) return;
  autoeqText.value = await file.text();
  autoeqName.value = file.name.replace(/ ParametricEQ\.txt$|\.txt$/i, "");
}

async function savePreset() {
  const name = window.prompt("Nome do preset:", preset.value?.name ?? "");
  if (!name || !preset.value) return;
  try {
    // O nome do arquivo não aceita / : ? e outros: vale o que foi gravado.
    preset.value.name = await dsp.presetSave(preset.value, name);
    remember(preset.value);
    presets.value = await dsp.presetList();
    info.value = `Preset "${preset.value.name}" salvo`;
    apply();
  } catch (e) {
    error.value = String(e);
  }
}
/** Seções do menu, com o que conta como "ligado" em cada uma (ponto verde). */
const TABS: { id: typeof tab.value; label: string; on: (p: Preset) => boolean }[] = [
  { id: "eq", label: "Equalizador", on: (p) => p.preamp_db !== 0 || p.filters.some((b) => b.enabled) },
  { id: "fix", label: "Correção do fone", on: (p) => !!p.correction?.enabled },
  { id: "space", label: "Espaço", on: (p) => p.effects.space !== "off" || p.crossfeed.enabled || p.ambiophonics.enabled },
  {
    id: "tone",
    label: "Timbre",
    on: ({ effects: e }) => e.bass_db !== 0 || e.treble_db !== 0 || e.clarity > 0 || e.width !== 100 || e.reverb > 0 || e.exciter || e.pultec,
  },
  {
    id: "master",
    label: "Masterização",
    on: ({ effects: e }) => e.saturation !== "off" || e.dac !== "linear" || e.semitones !== 0 || e.a432 || e.air || e.dynamics || e.auto_gain,
  },
  {
    id: "output",
    label: "Canais e caixas",
    on: ({ channels: c, ...p }) =>
      p.loudness.enabled || p.protection.enabled || c.balance !== 0 || c.mono || c.swap || c.invert_left || c.invert_right || c.delay_left_ms > 0 || c.delay_right_ms > 0,
  },
];

const TARGETS: { id: EqTarget; label: string; hint: string }[] = [
  { id: "stereo", label: "Estéreo", hint: "O equalizador vale para tudo" },
  { id: "mid", label: "Centro", hint: "Só o que está no meio: voz, baixo, bumbo" },
  { id: "side", label: "Laterais", hint: "Só o que está nos lados: ambiente, coros" },
];
function setTarget(t: EqTarget) {
  if (!preset.value) return;
  preset.value.eq_target = t;
  apply();
}

/** Curva pronta: troca só as bandas; correção do fone e efeitos continuam. */
function useCurve(name: string) {
  if (!preset.value) return;
  preset.value.name = name;
  preset.value.filters = eqCurve(name);
  saved.value = { name: "", json: "" };
  selected.value = -1;
  info.value = `Curva "${name}" aplicada`;
  apply();
}

async function pickPreset(value: string) {
  const [kind, name] = [value.slice(0, 2), value.slice(2)];
  if (kind === "c:") useCurve(name);
  else await loadPreset(name);
}
async function loadPreset(name: string) {
  if (!name) return;
  try {
    preset.value = await dsp.presetLoad(name);
    remember(preset.value);
    info.value = `Preset "${name}" carregado`;
    apply();
  } catch (e) {
    error.value = String(e);
  }
}
async function deletePreset() {
  const name = preset.value?.name;
  if (!isSaved.value || !window.confirm(`Apagar o preset "${name}"?`)) return;
  try {
    await dsp.presetDelete(name!);
    presets.value = await dsp.presetList();
  } catch (e) {
    error.value = String(e);
  }
}
/** Volta tudo ao neutro: efeitos, espaço e canais também. */
async function resetPreset() {
  try {
    preset.value = await dsp.presetFlat();
    selected.value = -1;
    info.value = "";
    apply();
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <div v-if="preset" class="flex flex-col gap-4">
    <!-- Cabeçalho: liga/desliga, presets, estado -->
    <section class="flex flex-wrap items-center gap-3 rounded-app-lg bg-app-card p-4">
      <button
        class="rounded-app px-4 py-2 font-semibold"
        :class="enabled ? 'bg-app-accent text-app-on-accent' : 'bg-app-card-raised text-app-text'"
        @click="toggleEnabled"
      >
        {{ enabled ? "DSP ligado" : "DSP desligado (bypass)" }}
      </button>
      <select
        class="rounded-app border border-app-border bg-app-panel px-3 py-2 text-app-text-strong"
        :value="isSaved && !modified ? `p:${preset.name}` : ''"
        @change="pickPreset(($event.target as HTMLSelectElement).value)"
      >
        <option value="" disabled>{{ preset.name }} ({{ modified ? "modificado" : "não salvo" }})</option>
        <optgroup v-if="presets.length" label="Meus presets">
          <option v-for="p in presets" :key="p" :value="`p:${p}`">{{ p }}</option>
        </optgroup>
        <optgroup label="Curvas prontas">
          <option v-for="c in EQ_CURVES" :key="c" :value="`c:${c}`">{{ c }}</option>
        </optgroup>
        <optgroup label="Curvas para fones (aproximadas)">
          <option v-for="c in HEADPHONES" :key="c" :value="`c:${c}`">{{ c }}</option>
        </optgroup>
      </select>
      <button class="rounded-app bg-app-card-raised px-3 py-2 text-app-text-strong" @click="savePreset">Salvar como…</button>
      <button class="rounded-app bg-app-card-raised px-3 py-2 text-app-text disabled:opacity-40" :disabled="!isSaved" @click="deletePreset">Apagar</button>
      <button class="rounded-app bg-app-card-raised px-3 py-2 text-app-text" @click="resetPreset">Zerar</button>

      <div class="ml-auto flex items-center gap-3 text-xs text-app-text-muted">
        <span>
          <span class="mr-1 inline-block h-2 w-2 rounded-full" :class="status?.running ? 'bg-app-accent' : 'bg-app-danger'" />
          CamillaDSP {{ status?.running ? status.state ?? "" : "parado" }}
        </span>
        <span>clip: {{ status?.clipped_samples ?? "-" }}</span>
        <div class="flex w-28 items-center gap-1" title="Nível de entrada (do cabo)">
          <span>in</span>
          <div class="h-2 flex-1 rounded-full bg-app-panel">
            <div class="h-2 rounded-full bg-app-accent" :style="{ width: `${((level(status?.capture_rms) + 60) / 60) * 100}%` }" />
          </div>
        </div>
      </div>
    </section>

    <section v-if="dspState.cable === false" class="rounded-app-lg bg-app-card p-4 text-sm">
      <p class="mb-3">
        <b class="text-app-text-strong">O equalizador precisa do VB-CABLE.</b>
        {{ player.state?.external ? "Sem ele, o som do Spotify não passa pelo Sintron." : "Sem ele a música toca, mas sem os efeitos." }}
      </p>
      <CableInstall />
    </section>
    <section v-else-if="player.state?.route_error" class="rounded-app-lg border border-app-danger bg-app-card p-4 text-sm">
      <b class="text-app-danger">O som do Spotify não está passando pelo Sintron.</b> {{ player.state.route_error }}
    </section>
    <section v-else-if="routingProblem" class="rounded-app-lg border border-app-danger bg-app-card p-4 text-sm">
      <b class="text-app-danger">O som do player não está chegando ao DSP.</b>
      No Mixer de volume do Windows, mude a saída do <b class="text-app-text-strong">{{ player.state?.external ? "Spotify" : "Microsoft Edge" }}</b> para
      <b class="text-app-text-strong">"CABLE Input (VB-Audio Virtual Cable)"</b>.
      <button class="ml-2 rounded-app bg-app-card-raised px-3 py-1 text-app-text-strong" @click="dsp.openVolumeMixer()">
        Abrir o Mixer de volume
      </button>
    </section>
    <p v-if="status?.error" class="text-sm text-app-danger">{{ status.error }}</p>

    <!-- Sem o cabo nenhum efeito age: só o aviso acima. -->
    <template v-if="dspState.cable !== false">
    <!-- Menu das seções -->
    <div role="tablist" aria-label="Efeitos" class="flex flex-wrap gap-2">
      <button
        v-for="t in TABS"
        :key="t.id"
        role="tab"
        :aria-selected="tab === t.id"
        class="flex items-center gap-2 rounded-app px-3 py-1.5 text-sm font-semibold"
        :class="tab === t.id ? 'bg-app-accent-soft text-app-accent' : 'bg-app-card text-app-text hover:bg-app-card-raised'"
        @click="tab = t.id"
      >
        {{ t.label }}
        <span v-if="t.on(preset)" class="h-1.5 w-1.5 rounded-full bg-app-accent" title="Em uso" />
      </button>
    </div>

    <!-- EQ paramétrico -->
    <section v-if="tab === 'eq'" class="rounded-app-lg bg-app-card p-4">
      <div class="mb-3 flex items-center">
        <h2 class="font-semibold text-app-text-strong">Equalizador paramétrico</h2>
        <div class="ml-auto flex gap-2">
          <button
            v-for="t in TARGETS"
            :key="t.id"
            class="rounded-app px-3 py-1 text-sm"
            :class="preset.eq_target === t.id ? 'bg-app-accent-soft text-app-accent' : 'bg-app-card-raised text-app-text'"
            :title="t.hint"
            :aria-pressed="preset.eq_target === t.id"
            @click="setTarget(t.id)"
          >
            {{ t.label }}
          </button>
        </div>
        <button class="ml-4 rounded-app bg-app-card-raised px-3 py-1 text-sm text-app-text-strong" @click="addBand">+ Banda</button>
      </div>
      <EqCurve v-model:selected="selected" :preset="preset" :dimmed="!enabled" :class="{ 'mb-4': preset.filters.length }" @apply="apply" />
      <div v-for="(b, i) in preset.filters" :key="i" :class="selected === i ? 'ring-2 ring-app-accent' : ''" class="mb-2 flex items-center gap-3 rounded-app bg-app-panel px-3 py-2 text-sm" @pointerdown="selected = i">
        <span class="w-4 text-center font-semibold text-app-text-strong">{{ i + 1 }}</span>
        <input v-model="b.enabled" type="checkbox" class="accent-[var(--app-accent)]" @change="apply" />
        <select :value="b.type" class="rounded-app-sm border border-app-border bg-app-card px-2 py-1 text-app-text-strong" @change="setType(b, ($event.target as HTMLSelectElement).value)">
          <option v-for="(label, t) in FILTER_LABELS" :key="t" :value="t">{{ label }}</option>
        </select>
        <label class="flex items-center gap-1">
          <input :value="b.freq" type="number" aria-label="Frequência" min="10" max="22000" class="w-20 rounded-app-sm border border-app-border bg-app-card px-2 py-1 text-right text-app-text-strong" @change="b.freq = typed($event, b.freq); apply()" />
          Hz
        </label>
        <input
          v-model.number="b.gain_db"
          type="range"
          min="-15"
          max="15"
          step="0.1"
          :disabled="!hasGain(b.type)"
          class="flex-1 disabled:opacity-30"
          @input="apply"
        />
        <span class="w-16 text-right tabular-nums" :class="{ 'opacity-30': !hasGain(b.type) }">{{ b.gain_db.toFixed(1) }} dB</span>
        <label class="flex items-center gap-1">
          Q
          <input :value="b.q" type="number" aria-label="Q" min="0.1" max="20" step="0.05" class="w-16 rounded-app-sm border border-app-border bg-app-card px-2 py-1 text-right text-app-text-strong" @change="b.q = typed($event, b.q); apply()" />
        </label>
        <button class="text-app-text-muted hover:text-app-danger" title="Remover banda" @click="removeBand(i)">✕</button>
      </div>
    </section>

    <!-- Pré-amplificação -->
    <section v-if="tab === 'eq'" class="rounded-app-lg bg-app-card p-4">
      <div class="flex items-center gap-4">
        <span class="w-40 font-semibold text-app-text-strong">Pré-amplificação</span>
        <input v-model.number="preset.preamp_db" type="range" min="-24" max="16" step="0.1" class="flex-1 accent-[var(--app-accent)]" @input="apply" />
        <span class="w-20 text-right tabular-nums">{{ preset.preamp_db.toFixed(1) }} dB</span>
      </div>
      <label class="mt-2 flex items-center gap-2 text-sm">
        <input v-model="preset.limiter.enabled" type="checkbox" class="accent-[var(--app-accent)]" @change="apply" />
        Limiter anti-clipping no fim da cadeia ({{ preset.limiter.clip_limit_db }} dBFS)
      </label>
    </section>

    <!-- Correção AutoEQ -->
    <section v-if="tab === 'fix'" class="rounded-app-lg bg-app-card p-4">
      <div class="mb-2 flex items-center gap-3">
        <h2 class="font-semibold text-app-text-strong">Correção do fone (AutoEQ)</h2>
        <button class="ml-auto rounded-app bg-app-card-raised px-3 py-1 text-sm text-app-text-strong" @click="showAutoeq = !showAutoeq">
          Importar…
        </button>
      </div>
      <div v-if="preset.correction" class="flex items-center gap-3 text-sm">
        <label class="flex items-center gap-2">
          <input v-model="preset.correction.enabled" type="checkbox" class="accent-[var(--app-accent)]" @change="apply" />
          <b class="text-app-text-strong">{{ preset.correction.name }}</b>
        </label>
        <span class="text-app-text-muted">
          {{ preset.correction.filters.length }} filtros, preamp {{ preset.correction.preamp_db }} dB
        </span>
        <button class="ml-auto text-app-text-muted hover:text-app-danger" @click="preset.correction = null; apply()">Remover</button>
      </div>
      <p v-else class="text-sm text-app-text-muted">Nenhuma correção. Importe o "ParametricEQ.txt" do seu fone (autoeq.app).</p>
      <div v-if="showAutoeq" class="mt-3 flex flex-col gap-2">
        <div class="flex gap-2">
          <input v-model="autoeqName" placeholder="Nome (ex.: Sennheiser HD 650)" class="flex-1 rounded-app border border-app-border bg-app-panel px-3 py-1 text-app-text-strong" />
          <input type="file" accept=".txt" class="text-xs" @change="loadAutoeqFile" />
        </div>
        <textarea
          v-model="autoeqText"
          rows="5"
          placeholder="Preamp: -6.2 dB&#10;Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.71&#10;..."
          class="rounded-app border border-app-border bg-app-panel p-2 font-mono text-xs text-app-text-strong"
        />
        <button class="self-start rounded-app bg-app-accent px-4 py-1 font-semibold text-app-on-accent" @click="importAutoeq">Aplicar correção</button>
      </div>
    </section>

    <SpatialEffects v-if="tab === 'space'" :preset="preset" @apply="apply" />
    <ToneEffects v-if="tab === 'tone'" :preset="preset" @apply="apply" />
    <MasterEffects v-if="tab === 'master'" :preset="preset" @apply="apply" />
    <OtherEffects v-if="tab === 'output'" :preset="preset" @apply="apply" />

    <p v-if="info" class="text-sm text-app-accent">{{ info }}</p>
    <p v-if="error" class="text-sm text-app-danger">{{ error }}</p>
    </template>
  </div>
</template>
