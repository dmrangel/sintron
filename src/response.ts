// Resposta em frequência dos biquads, com as mesmas fórmulas do CamillaDSP 4.1.3
// (src/filters/biquad.rs): a curva desenhada é a que o DSP aplica.
import type { Band } from "./dsp";

export const FS = 48000;

type Coef = [b0: number, b1: number, b2: number, a0: number, a1: number, a2: number];

export function coefs(b: Band): Coef {
  const w = (2 * Math.PI * Math.min(Math.max(b.freq, 1), FS / 2 - 1)) / FS;
  const sn = Math.sin(w);
  const cs = Math.cos(w);
  const q = Math.max(b.q, 0.01);
  const al = sn / (2 * q);
  const A = 10 ** (b.gain_db / 40);
  const be = (sn * Math.sqrt(A)) / q;
  switch (b.type) {
    case "peaking":
      return [1 + al * A, -2 * cs, 1 - al * A, 1 + al / A, -2 * cs, 1 - al / A];
    case "lowshelf":
      return [
        A * (A + 1 - (A - 1) * cs + be), 2 * A * (A - 1 - (A + 1) * cs), A * (A + 1 - (A - 1) * cs - be),
        A + 1 + (A - 1) * cs + be, -2 * (A - 1 + (A + 1) * cs), A + 1 + (A - 1) * cs - be,
      ];
    case "highshelf":
      return [
        A * (A + 1 + (A - 1) * cs + be), -2 * A * (A - 1 + (A + 1) * cs), A * (A + 1 + (A - 1) * cs - be),
        A + 1 - (A - 1) * cs + be, 2 * (A - 1 - (A + 1) * cs), A + 1 - (A - 1) * cs - be,
      ];
    case "lowpass":
      return [(1 - cs) / 2, 1 - cs, (1 - cs) / 2, 1 + al, -2 * cs, 1 - al];
    case "highpass":
      return [(1 + cs) / 2, -(1 + cs), (1 + cs) / 2, 1 + al, -2 * cs, 1 - al];
    case "notch":
      return [1, -2 * cs, 1, 1 + al, -2 * cs, 1 - al];
    case "bandpass":
      return [al, 0, -al, 1 + al, -2 * cs, 1 - al];
    case "allpass":
      return [1 - al, -2 * cs, 1 + al, 1 + al, -2 * cs, 1 - al];
  }
}

/** Magnitude (dB) de um filtro na frequência f. */
export function magDb([b0, b1, b2, a0, a1, a2]: Coef, f: number): number {
  const w = (2 * Math.PI * f) / FS;
  const [c1, s1, c2, s2] = [Math.cos(w), Math.sin(w), Math.cos(2 * w), Math.sin(2 * w)];
  const num = (b0 + b1 * c1 + b2 * c2) ** 2 + (b1 * s1 + b2 * s2) ** 2;
  const den = (a0 + a1 * c1 + a2 * c2) ** 2 + (a1 * s1 + a2 * s2) ** 2;
  return 10 * Math.log10(Math.max(num / den, 1e-12));
}

/** Soma das bandas ligadas em cada frequência. */
export function sumDb(bands: Band[], freqs: number[]): number[] {
  const cs = bands.filter((b) => b.enabled).map(coefs);
  return freqs.map((f) => cs.reduce((acc, c) => acc + magDb(c, f), 0));
}
