import type { Preset } from "../src/dsp";

/** Preset plano como o backend manda (Preset::default() em preset.rs). */
export const presetPlano = (): Preset => ({
  name: "Plano",
  preamp_db: 0,
  filters: [],
  eq_target: "stereo",
  correction: null,
  limiter: { enabled: true, clip_limit_db: -0.1 },
  crossfeed: { enabled: false, cutoff_hz: 700, level_db: 4.5 },
  ambiophonics: { enabled: false, delay_us: 70, attenuation_db: 3, low_hz: 250, high_hz: 5000 },
  channels: { balance: 0, mono: false, swap: false, invert_left: false, invert_right: false, delay_left_ms: 0, delay_right_ms: 0 },
  protection: { enabled: false, subsonic_hz: 20, ultrasonic_hz: 0 },
  loudness: { enabled: false, reference_level_db: -25, low_boost_db: 10, high_boost_db: 7 },
  effects: {
    space: "off", space_amount: 80, width: 100, bass_db: 0, treble_db: 0, clarity: 0, exciter: false, pultec: false,
    reverb: 0, saturation: "off", dac: "linear", air: false, dynamics: false, auto_gain: false, semitones: 0, a432: false,
  },
});
