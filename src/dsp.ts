// Tipos e comandos do DSP (espelham src-tauri/src/dsp/preset.rs).
import { invoke } from "@tauri-apps/api/core";
import { reactive } from "vue";

export type FilterType = "peaking" | "lowshelf" | "highshelf" | "lowpass" | "highpass" | "notch" | "bandpass" | "allpass";

export const FILTER_LABELS: Record<FilterType, string> = {
  peaking: "Peaking",
  lowshelf: "Low shelf",
  highshelf: "High shelf",
  lowpass: "Passa-baixa",
  highpass: "Passa-alta",
  notch: "Notch",
  bandpass: "Passa-banda",
  allpass: "All-pass",
};

export const hasGain = (t: FilterType) => t === "peaking" || t === "lowshelf" || t === "highshelf";

export interface Band {
  type: FilterType;
  freq: number;
  gain_db: number;
  q: number;
  enabled: boolean;
}

export interface Correction {
  name: string;
  preamp_db: number;
  filters: Band[];
  enabled: boolean;
}

export interface Crossfeed {
  enabled: boolean;
  cutoff_hz: number;
  level_db: number;
}

export interface Ambiophonics {
  enabled: boolean;
  delay_us: number;
  attenuation_db: number;
  low_hz: number;
  high_hz: number;
}

export interface RaceInfo {
  delay_us: number;
  delay_samples: number;
  gain_db: number;
}

// Presets clássicos do bs2b (bs2b.sourceforge.net).
export const CROSSFEED_PRESETS = [
  { label: "Padrão (bs2b)", cutoff_hz: 700, level_db: 4.5 },
  { label: "Chu Moy", cutoff_hz: 700, level_db: 6.0 },
  { label: "Jan Meier", cutoff_hz: 650, level_db: 9.5 },
];

/** R.A.C.E.: o atraso certo depende do ângulo das caixas (o som leva 115 µs a mais até o outro ouvido com caixas juntas e
 * 250 µs com caixas afastadas). Valores calculados com um modelo simples de cabeça, em 26/12/2026. */
export const RACE_PRESETS = [
  { label: "Notebook", hint: "caixas bem juntas", delay_us: 85, attenuation_db: 3, low_hz: 150, high_hz: 7000 },
  { label: "Caixas no PC", hint: "uns 60 cm entre elas", delay_us: 145, attenuation_db: 3, low_hz: 150, high_hz: 5000 },
  { label: "Caixas grandes", hint: "afastadas, na mesa ou sala", delay_us: 220, attenuation_db: 4, low_hz: 150, high_hz: 5000 },
];
/** O ajuste de fábrica até 26/12/2026: com caixas comuns, separava menos os lados do que sem o efeito. */
export const OLD_RACE = { delay_us: 70, attenuation_db: 3, low_hz: 250, high_hz: 5000 };
type RaceSet = typeof OLD_RACE;
export const sameRace = (a: RaceSet, b: RaceSet) =>
  a.delay_us === b.delay_us && a.attenuation_db === b.attenuation_db && a.low_hz === b.low_hz && a.high_hz === b.high_hz;

/** Curvas prontas: as do Vértice, com autorização do autor. Ganho (dB) em 31, 62, 125, 250, 500 Hz, 1, 2, 4, 8 e 16 kHz. */
const CURVES: Record<string, number[]> = {
  "Mais graves": [7, 6, 5, 3, 1, 0, 0, 0, 0, 0],
  "Sub-grave de cinema": [9, 7, 4, 1, -1, -1, 0, 1, 2, 2],
  "Clássica": [1, 1, 1, 0, 0, 0, 1, 2, 2, 1],
  "Dance": [5, 5, 3, 0, -2, -1, 2, 4, 5, 4],
  "Eletrônica": [6, 5, 2, 0, -2, 0, 2, 4, 5, 5],
  "Hip-hop / trap": [6, 5, 3, 1, -1, -1, 1, 2, 3, 4],
  "Jazz": [2, 1, 0, 1, 2, 2, 2, 2, 1, 1],
  "Metal": [5, 4, 2, -1, -2, 0, 3, 4, 5, 4],
  "Pop": [2, 2, 1, 0, 1, 2, 2, 3, 3, 2],
  "Rock": [4, 3, 2, 0, -1, 0, 2, 3, 4, 3],
  "Voz / podcast": [-2, -1, 0, 1, 3, 4, 3, 2, 1, 0],
  "Acústico": [2, 2, 1, 0, 1, 2, 2, 1, 1, 1],
  "Lounge": [3, 2, 1, 0, 0, 1, 2, 2, 1, 1],
  "Audiophile V-Shape": [5, 4, 2, -1, -2, -1, 1, 3, 5, 6],
  "Studio Reference": [0, 1, 0, 0, 0, 1, 1, 1, 2, 1],
};
/** Aproximações de 10 pontos; a correção medida do fone (AutoEQ) é mais precisa. */
const HEADPHONE_CURVES: Record<string, number[]> = {
  "Harman IE 2019 (intra-auricular)": [6, 5, 3, 0, -1, 0, 3, 5, 3, 1],
  "Harman Over-Ear 2018": [4, 4, 2, 0, -1, 1, 3, 4, 2, 1],
  "Oratory1990": [2, 2, 1, 0, 0, 1, 2, 3, 2, 0],
  "Sennheiser HD600/650": [5, 4, 2, 0, 0, 0, 1, 1, 2, 3],
  "Sony WH-1000XM4/XM5": [-3, -4, -3, -1, 1, 2, 3, 2, 2, 1],
  "AirPods Pro / Max": [3, 2, 1, 0, 0, 1, 2, 2, 3, 4],
  "KZ / CCA Planar": [2, 1, 0, 1, 2, 1, -2, -4, -2, 1],
  "Moondrop Blessing": [3, 2, 1, 0, 0, -1, 1, 2, 3, 2],
  "Beyerdynamic DT990": [4, 3, 1, 0, 1, 1, 0, -5, -4, 0],
};
export const EQ_CURVES = Object.keys(CURVES);
export const HEADPHONES = Object.keys(HEADPHONE_CURVES);
export const eqCurve = (name: string): Band[] =>
  (CURVES[name] ?? HEADPHONE_CURVES[name])
    .map((gain_db, i) => ({ type: "peaking" as const, freq: [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000][i], gain_db, q: 1.25, enabled: true }))
    .filter((b) => b.gain_db !== 0);

export interface Channels {
  balance: number;
  mono: boolean;
  swap: boolean;
  invert_left: boolean;
  invert_right: boolean;
  delay_left_ms: number;
  delay_right_ms: number;
}

export interface Protection {
  enabled: boolean;
  subsonic_hz: number;
  ultrasonic_hz: number;
}

/** O número digitado, dentro do que o campo aceita; vazio volta ao anterior. O CamillaDSP recusa o preset inteiro por um valor fora. */
export function typed(e: Event, before: number): number {
  const el = e.target as HTMLInputElement;
  const n = el.value.trim() === "" ? NaN : Number(el.value);
  const v = Number.isFinite(n) ? Math.min(Number(el.max), Math.max(Number(el.min), n)) : before;
  el.value = String(v);
  return v;
}

/** O reforço do loudness neste volume, em dB [graves, agudos] (espelha extras.rs::loudness_bands). */
export function loudnessNow(l: Loudness, volume: number): [number, number] {
  const part = volume <= 0 ? 0 : Math.min(1, Math.max(0, (40 * Math.log10(l.below_percent / volume)) / 20));
  return [part * l.low_boost_db, part * l.high_boost_db];
}
export interface Loudness {
  enabled: boolean;
  /** Volume do app (%) abaixo do qual age; completo 20 dB abaixo. */
  below_percent: number;
  low_boost_db: number;
  high_boost_db: number;
}

export type Space = "off" | "wide" | "room" | "orbit" | "surround" | "theater" | "holographic";

/** Efeitos que rodam antes do CamillaDSP (src-tauri/src/dsp/fx). */
export interface Effects {
  space: Space;
  space_amount: number;
  width: number;
  bass_db: number;
  treble_db: number;
  clarity: number;
  exciter: boolean;
  pultec: boolean;
  reverb: number;
  saturation: "off" | "triode" | "tape" | "transformer";
  dac: "linear" | "minimum" | "nos";
  air: boolean;
  dynamics: boolean;
  auto_gain: boolean;
  semitones: number;
  a432: boolean;
}

/** Sons prontos: cada um parte do normal. A velocidade não muda (o som chega ao vivo), só o tom. */
const NORMAL = { width: 100, bass_db: 0, treble_db: 0, clarity: 0, exciter: false, pultec: false, reverb: 0, saturation: "off", semitones: 0 } as const;
export const QUICK_SOUNDS: { label: string; effects: Partial<Effects> }[] = [
  { label: "Normal", effects: NORMAL },
  { label: "Mais graves", effects: { ...NORMAL, bass_db: 6, exciter: true, pultec: true } },
  { label: "Slowed + reverb (tom)", effects: { ...NORMAL, semitones: -4, reverb: 45, bass_db: 2 } },
  { label: "Nightcore (tom)", effects: { ...NORMAL, semitones: 4, treble_db: 2, clarity: 25 } },
  { label: "Lo-fi", effects: { ...NORMAL, semitones: -1, treble_db: -7, bass_db: 2, width: 80, saturation: "tape" } },
];

export type EqTarget = "stereo" | "mid" | "side";

export interface Preset {
  name: string;
  preamp_db: number;
  filters: Band[];
  eq_target: EqTarget;
  effects: Effects;
  correction: Correction | null;
  limiter: { enabled: boolean; clip_limit_db: number };
  crossfeed: Crossfeed;
  ambiophonics: Ambiophonics;
  channels: Channels;
  protection: Protection;
  loudness: Loudness;
  [extra: string]: unknown;
}

export interface DspSettings {
  enabled: boolean;
  preset: Preset;
  volume: number;
}

export interface DspStatus {
  cable?: boolean;
  running: boolean;
  state: string | null;
  capture_rms: number[] | null;
  playback_rms: number[] | null;
  clipped_samples: number | null;
  load: number | null;
  error: string | null;
}

export interface AudioOutputs {
  /** null = acompanhar a padrão do Windows. */
  chosen: string | null;
  current: string | null;
  list: { name: string; default: boolean }[];
}

/** Comum à barra do player e à tela do equalizador. */
/** `cable`: o VB-CABLE está instalado? null = ainda não se sabe. */
export const dspState = reactive({ enabled: true, running: false, volume: 100, cable: null as boolean | null });

export const dsp = {
  get: async () => {
    const s = await invoke<DspSettings>("dsp_get");
    dspState.enabled = s.enabled;
    dspState.volume = s.volume;
    return s;
  },
  setPreset: (preset: Preset) => invoke<void>("dsp_set_preset", { preset }),
  setEnabled: async (enabled: boolean) => {
    await invoke<void>("dsp_set_enabled", { enabled });
    dspState.enabled = enabled;
  },
  status: async () => {
    try {
      const s = await invoke<DspStatus>("dsp_status");
      dspState.running = s.running;
      dspState.cable = s.cable ?? null;
      return s;
    } catch (e) {
      dspState.running = false;
      throw e;
    }
  },
  setVolume: (percent: number) => invoke<void>("dsp_set_volume", { percent }),
  outputs: () => invoke<AudioOutputs>("audio_outputs"),
  setOutput: (name: string | null) => invoke<void>("set_audio_output", { name }),
  parseAutoeq: (name: string, text: string) => invoke<Correction>("autoeq_parse", { name, text }),
  raceInfo: (params: Ambiophonics) => invoke<RaceInfo>("race_info", { params }),
  presetList: () => invoke<string[]>("preset_list"),
  /** Devolve o nome que ficou no arquivo. */
  presetSave: (preset: Preset, name: string) => invoke<string>("preset_save", { preset, name }),
  presetFlat: () => invoke<Preset>("preset_flat"),
  presetLoad: (name: string) => invoke<Preset>("preset_load", { name }),
  presetDelete: (name: string) => invoke<void>("preset_delete", { name }),
  openVolumeMixer: () => invoke<void>("open_volume_mixer"),
  cableInstalled: async () => (dspState.cable = await invoke<boolean>("cable_installed")),
  installCable: async () => (dspState.cable = await invoke<boolean>("install_cable")),
  openCableSite: () => invoke<void>("open_cable_site"),
};
