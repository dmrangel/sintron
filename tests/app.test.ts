import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const { invoke, listeners } = vi.hoisted(() => ({ invoke: vi.fn(), listeners: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async (n: string, f: (e: { payload: unknown }) => void) => ((listeners[n] = f), () => {}) }));

import spotifyRs from "../src-tauri/src/spotify.rs?raw";
import App from "../src/App.vue";
import { nav, notify } from "../src/library";
import { player } from "../src/player";

let loggedIn = true;
let w: VueWrapper;
const page = { items: [], total: 0, next: null };
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).length;
const state = (over = {}) => ({
  device_id: "d", ready: true, active: true, paused: false, position: 0, duration: 1000, shuffle: false, repeat: 0, ts: Date.now(),
  track: { uri: "spotify:track:1", name: "YOLO", artists: "aespa", album: null, image: null }, ...over,
});
const space = (el: Element, repeat = false) => {
  const e = new KeyboardEvent("keydown", { code: "Space", key: " ", bubbles: true, cancelable: true, repeat });
  el.dispatchEvent(e);
  return e;
};

beforeEach(async () => {
  loggedIn = true;
  player.state = null;
  nav.stack = [{ name: "home" }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => {
    if (cmd === "app_status") return { client_id: "c", logged_in: loggedIn, device_ready: true, needs_relogin: false, redirect_uri: "" };
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_search") return { tracks: page, artists: page, albums: page, playlists: page };
    if (cmd === "lib_queue") return { current: null, next: [] };
    if (cmd.startsWith("lib_")) return page;
    if (cmd.startsWith("dsp")) return { volume: 100 };
  });
  w = mount(App, { attachTo: document.body });
  await flushPromises();
  listeners["player-state"]({ payload: state() });
  await flushPromises();
});
afterEach(() => w.unmount());

// 23/12/2026: Tab deixava o foco em "Próxima" e o Espaço pulava a música.
test("Espaço toca/pausa mesmo com outro botão em foco", () => {
  const e = space(w.get("[aria-label=Próxima]").element);
  expect(e.defaultPrevented).toBe(true);
  expect([calls("pause"), calls("next")]).toEqual([1, 0]);
  space(document.body, true);
  expect(calls("pause")).toBe(1);
});

test("Espaço escreve normalmente na busca", async () => {
  nav.stack = [{ name: "search" }];
  await flushPromises();
  expect(space(w.get("main input").element).defaultPrevented).toBe(false);
  expect(calls("pause")).toBe(0);
});

// 23/12/2026: o player caiu e o app seguiu dizendo "Player conectado".
test("player que caiu deixa de aparecer como conectado", async () => {
  expect(w.text()).toContain("Player conectado");
  listeners["player-state"]({ payload: state({ device_id: null, ready: false, active: false, paused: true, track: null }) });
  await flushPromises();
  expect(w.text()).not.toContain("Player conectado");
  expect(w.text()).toContain("Conectando o player");
});

test("sessão vencida volta para a tela de entrada", async () => {
  loggedIn = false;
  // A mensagem de verdade do backend: se ela mudar, a tela de entrada precisa continuar aparecendo.
  notify(/SESSION_EXPIRED: &str = "(.+)"/.exec(spotifyRs)![1], true);
  await flushPromises();
  expect(w.text()).toContain("Entrar com o Spotify");
});

test("voltar fica na área central, não no menu lateral", async () => {
  expect(w.find("aside [aria-label=Voltar]").exists()).toBe(false);
  const b = w.get("[aria-label=Voltar]");
  expect(b.attributes("disabled")).toBeDefined();
  nav.stack = [{ name: "home" }, { name: "queue" }];
  await flushPromises();
  await b.trigger("click");
  expect(nav.stack).toEqual([{ name: "home" }]);
});
