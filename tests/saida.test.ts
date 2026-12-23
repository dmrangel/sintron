import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import OutputMenu from "../src/components/OutputMenu.vue";

const speakers = { name: "Alto-falantes", default: false };
let state: { chosen: string | null; current: string; list: { name: string; default: boolean }[] };
let w: VueWrapper;
const items = () => w.findAll("[role=menuitemradio]");
const marked = () => w.findAll("[aria-checked=true]").map((i) => i.text());

beforeEach(async () => {
  vi.useFakeTimers();
  state = { chosen: null, current: "Fones", list: [speakers, { name: "Fones", default: true }] };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { name: string | null }) => {
    if (cmd === "audio_outputs") return { ...state };
    if (cmd === "set_audio_output") state.chosen = a.name;
  });
  w = mount(OutputMenu, { attachTo: document.body });
  await w.get("[aria-label='Saída de áudio']").trigger("click");
  await flushPromises();
});
afterEach(() => w.unmount());

test("lista as saídas e troca a escolhida", async () => {
  expect(items().map((i) => i.text())).toEqual(["Padrão do WindowsFones", "Alto-falantes", "Fones"]);
  expect(marked()).toEqual(["Padrão do WindowsFones"]);
  await items()[1].trigger("click");
  await flushPromises();
  expect(marked()).toEqual(["Alto-falantes"]);
  await items()[0].trigger("click");
  await flushPromises();
  expect(state.chosen).toBe(null);
});

test("fone escolhido e desconectado continua na lista e volta sozinho", async () => {
  state = { chosen: "Fones", current: "Alto-falantes", list: [{ ...speakers, default: true }] };
  await vi.advanceTimersByTimeAsync(1500);
  expect(marked()).toEqual([expect.stringContaining("Desconectada")]);
  state = { chosen: "Fones", current: "Fones", list: [speakers, { name: "Fones", default: true }] };
  await vi.advanceTimersByTimeAsync(1500);
  expect(marked()).toEqual(["Fones"]);
});

test("fechado, para de consultar", async () => {
  window.dispatchEvent(new Event("pointerdown"));
  await flushPromises();
  expect(items().length).toBe(0);
  const before = invoke.mock.calls.length;
  await vi.advanceTimersByTimeAsync(5000);
  expect(invoke.mock.calls.length).toBe(before);
});
