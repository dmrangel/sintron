import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const { invoke, listeners } = vi.hoisted(() => ({ invoke: vi.fn(), listeners: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async (n: string, f: (e: { payload: unknown }) => void) => ((listeners[n] = f), () => {}) }));

import App from "../src/App.vue";
import { nav } from "../src/library";
import { player } from "../src/player";
import { presetPlano } from "./preset";

let on: boolean;
let w: VueWrapper;
const names = () => invoke.mock.calls.map((c) => c[0] as string);
const button = (text: string) => w.findAll("button").find((b) => b.text() === text);

beforeEach(async () => {
  on = false;
  player.state = null;
  nav.stack = [{ name: "home" }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { on: boolean }) => {
    if (cmd === "app_status") return { client_id: null, logged_in: false, device_ready: false, needs_relogin: false, redirect_uri: "", app_mode: on };
    if (cmd === "set_app_mode") on = a.on;
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "dsp_status") return { running: true };
    if (cmd === "preset_list") return [];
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
