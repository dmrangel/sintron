// A curva desenhada na tela tem de ser a que o CamillaDSP aplica (o som dele é medido em real_tests.rs).
import { expect, test } from "vitest";
import type { Band } from "../src/dsp";
import { sumDb } from "../src/response";

const at = (type: Band["type"], over: Partial<Band>, ...freqs: number[]) =>
  sumDb([{ type, freq: 1000, gain_db: 6, q: Math.SQRT1_2, enabled: true, ...over }], freqs).map((v) => Math.round(v * 10) / 10 + 0);

test("cada tipo de filtro tem a forma certa", () => {
  expect(at("peaking", { q: 1 }, 20, 1000, 20000)).toEqual([0, 6, 0]);
  expect(at("lowshelf", {}, 20, 1000, 20000)).toEqual([6, 3, 0]);
  expect(at("highshelf", {}, 20, 1000, 20000)).toEqual([0, 3, 6]);
  expect(at("lowpass", {}, 20, 1000)).toEqual([0, -3]);
  expect(at("highpass", {}, 1000, 20000)).toEqual([-3, 0]);
  expect(at("bandpass", {}, 1000)).toEqual([0]);
  expect(at("allpass", {}, 100, 1000, 10000)).toEqual([0, 0, 0]);
  expect(at("notch", {}, 1000)[0]).toBeLessThan(-60);
  expect(at("lowpass", {}, 10000)[0]).toBeLessThan(-39);
});

test("bandas somam, a desligada não conta e valor ruim não vira número inválido", () => {
  const b = (over: Partial<Band>): Band => ({ type: "peaking", freq: 1000, gain_db: 6, q: 1, enabled: true, ...over });
  expect(sumDb([b({}), b({ gain_db: -2 }), b({ enabled: false })], [1000])[0]).toBeCloseTo(4, 5);
  expect(sumDb([], [20, 1000])).toEqual([0, 0]);
  for (const bad of [b({ freq: 0 }), b({ freq: 99999 }), b({ q: 0 })]) for (const v of sumDb([bad], [20, 1000, 20000])) expect(Number.isFinite(v)).toBe(true);
});
