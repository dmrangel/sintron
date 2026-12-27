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

/** Curvas prontas do equalizador: [tipo, Hz, dB, Q]. */
type Curve = [FilterType, number, number, number][];
const CURVES: Record<string, Curve> = {
  "Mais graves": [["lowshelf", 90, 6, 0.7], ["peaking", 250, -1.5, 1]],
  "Sub-grave de cinema": [["lowshelf", 55, 8, 0.8], ["peaking", 200, -2, 1], ["highshelf", 9000, 1.5, 0.7]],
  Clássica: [["lowshelf", 100, 1, 0.7], ["peaking", 3000, -1, 0.8], ["highshelf", 9000, 2, 0.7]],
  Dance: [["lowshelf", 80, 5, 0.8], ["peaking", 450, -2, 0.9], ["highshelf", 5000, 3.5, 0.7]],
  Eletrônica: [["lowshelf", 70, 5.5, 0.8], ["peaking", 600, -1.5, 0.8], ["highshelf", 7000, 4, 0.7]],
  "Hip-hop / trap": [["lowshelf", 65, 6, 0.8], ["peaking", 350, -2, 1], ["peaking", 3500, 1.5, 1], ["highshelf", 10000, 2, 0.7]],
  Jazz: [["lowshelf", 110, 1.5, 0.7], ["peaking", 1200, 1.5, 0.6], ["highshelf", 9000, 1, 0.7]],
  Metal: [["lowshelf", 90, 3.5, 0.8], ["peaking", 500, -3, 0.9], ["peaking", 3500, 2.5, 0.9], ["highshelf", 9000, 3, 0.7]],
  Pop: [["lowshelf", 90, 2, 0.7], ["peaking", 2500, 2, 0.8], ["highshelf", 10000, 2, 0.7]],
  Rock: [["lowshelf", 95, 3.5, 0.7], ["peaking", 550, -1.5, 0.9], ["highshelf", 4500, 2.5, 0.7]],
  "Voz / podcast": [["highpass", 80, 0, 0.7], ["peaking", 250, -2, 1], ["peaking", 2500, 3.5, 0.8], ["highshelf", 10000, -1, 0.7]],
  Acústico: [["lowshelf", 100, 1.5, 0.7], ["peaking", 2200, 1.5, 0.8], ["highshelf", 11000, 1.5, 0.7]],
  Lounge: [["lowshelf", 90, 2.5, 0.7], ["peaking", 1500, 1, 0.7], ["highshelf", 8000, -1, 0.7]],
  // A do Vértice (10 bandas, com autorização do autor) em 5; no lugar da nossa "Curva em V", que apagava a voz.
  "Audiophile V-Shape": [["peaking", 30, 1, 0.4], ["lowshelf", 140, 5, 0.7], ["peaking", 500, -2.5, 0.6], ["peaking", 7600, 6, 0.4], ["highshelf", 15000, 4.5, 1.3]],
};
export const EQ_CURVES = Object.keys(CURVES);
export const eqCurve = (name: string): Band[] => CURVES[name].map(([type, freq, gain_db, q]) => ({ type, freq, gain_db, q, enabled: true }));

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

export interface Loudness {
  enabled: boolean;
  reference_level_db: number;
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
  presetSave: (preset: Preset, name: string) => invoke<void>("preset_save", { preset, name }),
  presetLoad: (name: string) => invoke<Preset>("preset_load", { name }),
  presetDelete: (name: string) => invoke<void>("preset_delete", { name }),
  openVolumeMixer: () => invoke<void>("open_volume_mixer"),
  cableInstalled: async () => (dspState.cable = await invoke<boolean>("cable_installed")),
  installCable: async () => (dspState.cable = await invoke<boolean>("install_cable")),
  openCableSite: () => invoke<void>("open_cable_site"),
};
