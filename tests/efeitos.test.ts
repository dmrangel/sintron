import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import EqPage from "../src/components/EqPage.vue";
import { dspState, EQ_CURVES, eqCurve, HEADPHONES, type Preset } from "../src/dsp";
import { sumDb } from "../src/response";
import { presetPlano } from "./preset";

let w: VueWrapper;
let sent: Preset[];
const button = (text: string) => w.findAll("button").find((b) => b.text().startsWith(text))!;
const open = (tab: string) => w.findAll("[role=tab]").find((t) => t.text() === tab)!.trigger("click");
const applied = async () => {
  await vi.advanceTimersByTimeAsync(100);
  await flushPromises();
  return sent[sent.length - 1];
};

beforeEach(async () => {
  vi.useFakeTimers();
  sent = [];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { preset: Preset }) => {
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "preset_list") return ["Meu fone"];
    if (cmd === "preset_load") return { ...presetPlano(), name: "Meu fone" };
    if (cmd === "dsp_status") return { running: true, state: "Running", capture_rms: [-20, -20] };
    if (cmd === "dsp_set_preset") sent.push(a.preset);
  });
  w = mount(EqPage);
  await flushPromises();
});
afterEach(() => {
  w.unmount();
  vi.useRealTimers();
});

test("um efeito espacial por vez", async () => {
  await open("Espaço");
  await button("Crossfeed").trigger("click");
  expect((await applied()).crossfeed.enabled).toBe(true);
  await button("Sala 3D").trigger("click");
  let p = await applied();
  expect([p.effects.space, p.crossfeed.enabled, p.ambiophonics.enabled]).toEqual(["room", false, false]);
  await button("Ambiophonic").trigger("click");
  p = await applied();
  expect([p.effects.space, p.ambiophonics.enabled]).toEqual(["off", true]);
});

test("som pronto parte do normal, sem somar com o anterior", async () => {
  await open("Timbre");
  await button("Lo-fi").trigger("click");
  await button("Mais graves").trigger("click");
  const { effects } = await applied();
  expect([effects.bass_db, effects.treble_db, effects.saturation, effects.semitones]).toEqual([6, 0, "off", 0]);
});

test("saturação, DAC e equalizador só nas laterais", async () => {
  await open("Masterização");
  await button("Fita").trigger("click");
  await button("NOS").trigger("click");
  await open("Equalizador");
  await button("Laterais").trigger("click");
  const p = await applied();
  expect([p.effects.saturation, p.effects.dac, p.eq_target]).toEqual(["tape", "nos", "side"]);
});

test("curva pronta troca as bandas e mantém os efeitos; preset salvo continua abrindo", async () => {
  await open("Masterização");
  await button("Fita").trigger("click");
  await w.get("select").setValue("c:Rock");
  let p = await applied();
  expect([p.name, p.filters.length > 0, p.effects.saturation]).toEqual(["Rock", true, "tape"]);
  await w.get("select").setValue("p:Meu fone");
  p = await applied();
  expect([p.name, p.filters.length]).toEqual(["Meu fone", 0]);
});

// 23/12/2026: tudo numa página só obrigava a rolar muito para chegar num efeito.
test("uma seção por vez, e o menu marca as que estão em uso", async () => {
  const used = () => w.findAll("[role=tab]").filter((t) => t.find("[title='Em uso']").exists()).map((t) => t.text());
  await open("Timbre");
  expect(w.findAll("section h2").map((h) => h.text())).toEqual(["Timbre e ambiência"]);
  expect(used()).toEqual([]);
  await button("Mais graves").trigger("click");
  expect(used()).toEqual(["Timbre"]);
  await button("Normal").trigger("click");
  expect(used()).toEqual([]);
  await open("Equalizador");
});

// 27/12/2026: "o loudness adaptativo não funciona": só agia abaixo de 24% do volume, e a tela não dizia.
test("loudness age no volume normal e a tela diz quanto", async () => {
  await open("Canais e caixas");
  dspState.volume = 100;
  await w.findAll("label").find((l) => l.text() === "Loudness adaptativo")!.get("input").setValue(true);
  expect(w.text()).toContain("em 100%: sem reforço");
  dspState.volume = 50;
  await flushPromises();
  expect(w.text()).toContain("em 50%: graves +6.0 dB, agudos +4.2 dB");
  dspState.volume = 0;
  await flushPromises();
  expect(w.text()).toContain("sem reforço");
  dspState.volume = 100;
  await open("Equalizador");
});

test("curvas prontas cabem na tela do equalizador", () => {
  const freqs = Array.from({ length: 100 }, (_, i) => 20 * 1000 ** (i / 99));
  expect(EQ_CURVES.length + HEADPHONES.length).toBe(24);
  for (const c of [...EQ_CURVES, ...HEADPHONES]) expect(Math.max(...sumDb(eqCurve(c), freqs)), c).toBeLessThan(12);
});
