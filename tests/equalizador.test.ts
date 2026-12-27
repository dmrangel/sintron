// Tela do equalizador: todo controle tem de agir, e os presets têm de ir e voltar. Erros achados em 27/12/2026.
import { flushPromises, mount, type DOMWrapper, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import EqPage from "../src/components/EqPage.vue";
import { dspState, type Preset } from "../src/dsp";
import { player } from "../src/player";
import { presetPlano } from "./preset";

let w: VueWrapper;
let sent: Preset[];
let files: Record<string, Preset>;
let rms: number[];
let refuse = "";
const copy = <T,>(x: T): T => JSON.parse(JSON.stringify(x));
const button = (text: string) => w.findAll("button").find((b) => b.text().startsWith(text))!;
const open = (tab: string) => w.findAll("[role=tab]").find((t) => t.text() === tab)!.trigger("click");
const select = () => w.get("select");
const shown = () => (select().element as HTMLSelectElement).selectedOptions[0]?.text;
const polls = () => invoke.mock.calls.filter((c) => c[0] === "dsp_status").length;
const applied = async () => {
  await vi.advanceTimersByTimeAsync(100);
  await flushPromises();
  return sent[sent.length - 1];
};

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("confirm", () => true);
  sent = [];
  rms = [-20, -20];
  refuse = "";
  files = { "Meu fone": { ...presetPlano(), name: "Meu fone", preamp_db: -3 } };
  player.state = null;
  Object.assign(dspState, { enabled: true, volume: 100 });
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { preset: Preset; name: string; enabled: boolean }) => {
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "preset_list") return Object.keys(files);
    if (cmd === "preset_load") return copy(files[a.name]);
    if (cmd === "preset_flat") return presetPlano();
    if (cmd === "preset_delete") delete files[a.name];
    if (cmd === "preset_save") {
      const name = a.name.replace("/", "-");
      files[name] = { ...copy(a.preset), name };
      return name;
    }
    if (cmd === "autoeq_parse") return { name: a.name, preamp_db: -6, filters: [], enabled: true };
    if (cmd === "race_info") return { delay_us: 83, delay_samples: 4, gain_db: -1 };
    if (cmd === "dsp_status") return { running: true, cable: true, state: "Running", capture_rms: rms };
    if (cmd === "dsp_set_enabled" && refuse) throw refuse;
    if (cmd === "dsp_set_preset") sent.push(a.preset);
  });
  w = mount(EqPage);
  await flushPromises();
});
afterEach(() => {
  w.unmount();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Põe outro valor válido no controle. */
async function change(c: DOMWrapper<Element>) {
  const el = c.element as HTMLInputElement;
  if (el.type === "checkbox") return c.setValue(!el.checked);
  const to = Number(el.value) === Number(el.max) ? el.min : el.max;
  await c.setValue(to);
}

test("todo controle do equalizador muda o som, em todas as seções", async () => {
  const seen: string[] = [];
  const everyInput = async (where: string) => {
    const inputs = () => w.findAll("input[type=range], input[type=checkbox], input[type=number]");
    for (let i = 0; i < inputs().length; i++) {
      const c = inputs()[i];
      if ((c.element as HTMLInputElement).disabled) continue;
      const label = c.element.closest("label, div")?.textContent?.trim().slice(0, 40);
      const before = JSON.stringify(await applied());
      await change(c);
      expect(JSON.stringify(await applied()), `${where}: "${label}" não fez nada`).not.toBe(before);
      seen.push(`${where} ${label}`);
      // Desligar esconderia os controles de dentro.
      if ((c.element as HTMLInputElement).type === "checkbox" && !(c.element as HTMLInputElement).checked) await change(inputs()[i]);
    }
  };
  await button("+ Banda").trigger("click");
  await everyInput("Equalizador");
  for (const mode of ["Crossfeed", "Ambiophonic", "Amplo", "Sala 3D", "Órbita 8D", "Surround", "Cinema", "Holográfico"]) {
    await open("Espaço");
    await button(mode).trigger("click");
    await everyInput(mode);
  }
  for (const tab of ["Timbre", "Masterização", "Canais e caixas"]) {
    await open(tab);
    await everyInput(tab);
  }
  expect(seen.length).toBeGreaterThan(35);
  await open("Equalizador");
});

test("campo vazio ou fora do limite não trava os outros ajustes", async () => {
  await button("+ Banda").trigger("click");
  const field = (name: string) => w.get(`[aria-label='${name}']`);
  for (const [name, typed, want] of [["Frequência", "", 1000], ["Frequência", "0", 10], ["Frequência", "99999", 22000], ["Q", "0", 0.1], ["Q", "", 0.1]] as const) {
    await field(name).setValue(typed);
    const b = (await applied()).filters[0];
    expect(name === "Q" ? b.q : b.freq, `${name} "${typed}"`).toBe(want);
    expect(Number((field(name).element as HTMLInputElement).value)).toBe(want);
  }
});

test("curva com barra no nome salva, aparece como salva e pode ser apagada", async () => {
  await select().setValue("c:Hip-hop / trap");
  expect(shown()).toBe("Hip-hop / trap (não salvo)");
  expect(button("Apagar").attributes("disabled")).toBeDefined();
  vi.stubGlobal("prompt", (_: string, name: string) => name);
  await button("Salvar como").trigger("click");
  await flushPromises();
  expect(shown()).toBe("Hip-hop - trap");
  await button("Apagar").trigger("click");
  await flushPromises();
  expect(Object.keys(files)).toEqual(["Meu fone"]);
});

test("preset mexido mostra que mudou e pode ser carregado de novo", async () => {
  await select().setValue("p:Meu fone");
  await flushPromises();
  expect(shown()).toBe("Meu fone");
  await button("+ Banda").trigger("click");
  expect(shown()).toBe("Meu fone (modificado)");
  await select().setValue("p:Meu fone");
  await flushPromises();
  expect(shown()).toBe("Meu fone");
  expect((await applied()).filters).toEqual([]);
});

test("curva com o nome de um preset do usuário não se passa por ele", async () => {
  files.Rock = { ...presetPlano(), name: "Rock" };
  w.unmount();
  w = mount(EqPage);
  await flushPromises();
  await select().setValue("c:Rock");
  expect(shown()).toBe("Rock (não salvo)");
  expect(button("Apagar").attributes("disabled")).toBeDefined();
});

test("Zerar volta tudo ao neutro, com os efeitos", async () => {
  await open("Timbre");
  await button("Mais graves").trigger("click");
  await button("Zerar").trigger("click");
  await flushPromises();
  expect(await applied()).toEqual(presetPlano());
  expect(w.findAll("[title='Em uso']")).toEqual([]);
  await open("Equalizador");
});

test("segundo arquivo do AutoEQ traz o próprio nome", async () => {
  await open("Correção do fone");
  const pick = async (name: string) => {
    const input = w.get("input[type=file]");
    Object.defineProperty(input.element, "files", { value: [new File(["Preamp: -6 dB"], name)], configurable: true });
    await input.trigger("change");
    await flushPromises();
  };
  await button("Importar").trigger("click");
  await pick("HD 650 ParametricEQ.txt");
  await pick("DT 990 ParametricEQ.txt");
  await button("Aplicar correção").trigger("click");
  await flushPromises();
  expect((await applied()).correction?.name).toBe("DT 990");
  await button("Importar").trigger("click");
  expect((w.get("input[placeholder^=Nome]").element as HTMLInputElement).value).toBe("");
  await open("Equalizador");
});

test("som que não chega ao equalizador vira aviso", async () => {
  rms = [-1000, -1000];
  player.state = { ready: true, active: true, paused: false } as typeof player.state;
  await vi.advanceTimersByTimeAsync(3000);
  expect(w.text()).not.toContain("não está chegando");
  await vi.advanceTimersByTimeAsync(3000);
  expect(w.text()).toContain("O som do player não está chegando ao DSP.");
  rms = [-20, -20];
  await vi.advanceTimersByTimeAsync(600);
  expect(w.text()).not.toContain("não está chegando");
});

test("sair da tela no meio de uma resposta não deixa ninguém consultando", async () => {
  let answer = (_: unknown) => {};
  invoke.mockImplementation((cmd: string) => (cmd === "dsp_status" ? new Promise((r) => (answer = r)) : Promise.resolve()));
  await vi.advanceTimersByTimeAsync(600);
  w.unmount();
  const before = polls();
  answer({ running: true });
  await vi.advanceTimersByTimeAsync(3000);
  expect(polls()).toBe(before);
});

test("ligar o DSP com o CamillaDSP fora do ar mostra o erro e o que ficou valendo", async () => {
  refuse = "CamillaDSP parado";
  await button("DSP ligado").trigger("click");
  await flushPromises();
  expect(w.text()).toContain("CamillaDSP parado");
  expect(invoke.mock.calls.filter((c) => c[0] === "dsp_get").length).toBe(2);
});

// O duplo clique num ponto criava outra banda igual em cima e dobrava o ganho: o svg prendia o ponteiro e ficava com o clique.
test("duplo clique no ponto da curva zera a banda, e no vazio cria outra", async () => {
  await button("+ Banda").trigger("click");
  const point = w.get("svg g[role=slider]");
  await point.trigger("keydown", { key: "ArrowUp" });
  expect((await applied()).filters[0].gain_db).toBe(0.5);
  let owner: Element = point.element;
  for (const el of [point.element, point.element.closest("svg")!]) (el as unknown as { setPointerCapture: () => void }).setPointerCapture = () => (owner = el);
  await point.trigger("pointerdown", { button: 0, pointerId: 1 });
  await point.trigger("pointerup");
  owner.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  expect((await applied()).filters.map((b) => b.gain_db)).toEqual([0]);
  await w.get("svg.touch-none").trigger("dblclick");
  expect((await applied()).filters.length).toBe(2);
});
