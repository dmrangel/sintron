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
  taps: number;
}

// Presets clássicos do bs2b (bs2b.sourceforge.net).
export const CROSSFEED_PRESETS = [
  { label: "Padrão (bs2b)", cutoff_hz: 700, level_db: 4.5 },
  { label: "Chu Moy", cutoff_hz: 700, level_db: 6.0 },
  { label: "Jan Meier", cutoff_hz: 650, level_db: 9.5 },
];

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

export interface Preset {
  name: string;
  preamp_db: number;
  filters: Band[];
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
export const dspState = reactive({ enabled: true, running: false, volume: 100 });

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
};
