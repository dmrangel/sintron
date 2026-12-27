import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const { invoke, listeners } = vi.hoisted(() => ({ invoke: vi.fn(), listeners: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async (n: string, f: (e: { payload: unknown }) => void) => ((listeners[n] = f), () => {}) }));

import App from "../src/App.vue";
import { dsp } from "../src/dsp";
import { nav } from "../src/library";
import { player } from "../src/player";
import { presetPlano } from "./preset";

let on: boolean;
let clientId: string | null = null;
let cable: boolean | undefined;
let w: VueWrapper;
const names = () => invoke.mock.calls.map((c) => c[0] as string);
const button = (text: string) => w.findAll("button").find((b) => b.text() === text);

beforeEach(async () => {
  on = false;
  player.state = null;
  nav.stack = [{ name: "home" }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { on: boolean }) => {
    if (cmd === "app_status") return { client_id: clientId, logged_in: false, device_ready: false, needs_relogin: false, redirect_uri: "", app_mode: on };
    if (cmd === "set_app_mode") on = a.on;
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "dsp_status") return { running: true, cable };
    if (cmd === "preset_list") return [];
    if (cmd === "cable_installed") return !!cable;
  });
  w = mount(App, { attachTo: document.body });
  await flushPromises();
});
afterEach(() => w.unmount());

test("sem Premium abre no equalizador, controla o aplicativo e nunca chama a Web API", async () => {
  await button("Usar com o aplicativo do Spotify")!.trigger("click");
  await flushPromises();
  expect(w.text()).toContain("Equalizador paramétrico");
  expect(w.text()).toContain("Abra o aplicativo do Spotify");
  listeners["player-state"]({
    payload: {
      device_id: null, ready: true, active: true, paused: false, position: 0, duration: 1000, shuffle: false, repeat: 0, ts: Date.now(), external: true,
      track: { uri: "app:Halo|Beyoncé", name: "Halo", artists: "Beyoncé", album: "", image: null },
    },
  });
  await flushPromises();
  expect(w.text()).not.toContain("não está passando");
  expect(w.get("footer").text()).toContain("Halo");
  expect(w.find("[aria-label=Aleatório]").exists()).toBe(false);
  await w.get("[aria-label=Próxima]").trigger("click");
  expect(names()).toContain("next");
  expect(names().filter((n) => n.startsWith("lib_"))).toEqual([]);

  listeners["player-state"]({ payload: { ...player.state, route_error: "O VB-CABLE não está instalado." } });
  await flushPromises();
  expect(w.text()).toContain("O VB-CABLE não está instalado.");

  await button("Entrar com Premium")!.trigger("click");
  await flushPromises();
  expect(on).toBe(false);
  expect(w.text()).toContain("Bem-vindo ao Sintron");
});

// 23/12/2026: na primeira abertura, com ou sem Client ID salvo, as duas opções têm de aparecer.
test("a tela de entrada sempre oferece os dois modos", async () => {
  expect(w.find("input[placeholder^='Client ID']").exists()).toBe(true);
  expect(button("Usar com o aplicativo do Spotify")).toBeTruthy();
});

// Com um Client ID errado salvo, só restava tentar entrar num app que não existe.
test("dá para trocar um Client ID errado", async () => {
  w.unmount();
  clientId = "0".repeat(32);
  w = mount(App, { attachTo: document.body });
  await flushPromises();
  clientId = null;
  expect(button("Usar com o aplicativo do Spotify")).toBeTruthy();
  await button("Trocar o Client ID")!.trigger("click");
  await w.get("input[placeholder^='Client ID']").setValue("a".repeat(32));
  await button("Entrar")!.trigger("click");
  await flushPromises();
  expect(invoke).toHaveBeenCalledWith("set_client_id", { clientId: "a".repeat(32) });
});

// 27/12/2026: com o Spotify fechado, a primeira notícia se perdia e a tela agia como no modo Premium.
test("com o Spotify fechado a tela já sabe o modo: sem aleatório, repetir nem busca", async () => {
  await button("Usar com o aplicativo do Spotify")!.trigger("click");
  await flushPromises();
  expect(w.find("[aria-label=Aleatório]").exists()).toBe(false);
  expect(w.find("[aria-label=Repetir]").exists()).toBe(false);
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }));
  expect(nav.stack.map((r) => r.name)).toEqual(["eq"]);
});

test("sem o cabo o volume não finge funcionar", async () => {
  await button("Usar com o aplicativo do Spotify")!.trigger("click");
  await flushPromises();
  const volume = () => w.get("footer [aria-label=Volume]").attributes("disabled");
  cable = true;
  await dsp.status();
  await flushPromises();
  expect(volume()).toBeUndefined();
  cable = false;
  await dsp.status();
  await flushPromises();
  expect(volume()).toBeDefined();
  cable = undefined;
  await dsp.status();
});
