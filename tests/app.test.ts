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
let dspOn = true;
let dspRunning = true;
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
  loggedIn = dspOn = dspRunning = true;
  player.state = null;
  nav.stack = [{ name: "home" }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => {
    if (cmd === "app_status") return { client_id: "c", logged_in: loggedIn, device_ready: true, needs_relogin: false, redirect_uri: "" };
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_search") return { tracks: page, artists: page, albums: page, playlists: page };
    if (cmd === "lib_profile") return { id: "eu", name: "Ana", image: "foto.jpg" };
    if (cmd === "lib_queue") return { current: null, next: [] };
    if (cmd.startsWith("lib_")) return page;
    if (cmd === "dsp_get") return { volume: 100, enabled: dspOn, preset: null };
    if (cmd === "dsp_status") return { running: dspRunning };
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

test("voltar fica na área central e some no Início", async () => {
  expect(w.find("[aria-label=Voltar]").exists()).toBe(false);
  nav.stack = [{ name: "home" }, { name: "queue" }];
  await flushPromises();
  expect(w.find("aside [aria-label=Voltar]").exists()).toBe(false);
  await w.get("[aria-label=Voltar]").trigger("click");
  expect(nav.stack).toEqual([{ name: "home" }]);
  // Também quando se chega ao Início pelo menu, com telas para trás.
  nav.stack = [{ name: "home" }, { name: "queue" }, { name: "home" }];
  await flushPromises();
  expect(w.find("[aria-label=Voltar]").exists()).toBe(false);
});

test("menu de perfil mostra o nome e sai da conta; Configurações não tem mais o botão", async () => {
  await w.get("[aria-label='Sua conta']").trigger("click");
  expect(w.text()).toContain("Ana");
  nav.stack = [{ name: "home" }, { name: "settings" }];
  await flushPromises();
  expect(w.get("main").text()).not.toContain("Sair da conta");
  loggedIn = false;
  await w.findAll("button").find((b) => b.text() === "Sair da conta")!.trigger("click");
  await flushPromises();
  expect(calls("logout")).toBe(1);
  expect(w.text()).toContain("Entrar com o Spotify");
});

test("registro do player abre, mostra as linhas e fecha", async () => {
  nav.stack = [{ name: "home" }, { name: "settings" }];
  await flushPromises();
  listeners["player-log"]({ payload: "o Edge do player fechou" });
  await flushPromises();
  const b = w.get("[aria-controls=player-log]");
  expect([b.attributes("aria-expanded"), w.get("#player-log").attributes("inert")]).toEqual(["false", ""]);
  await b.trigger("click");
  expect([b.attributes("aria-expanded"), w.get("#player-log").attributes("inert")]).toEqual(["true", undefined]);
  expect(w.get("#player-log").text()).toContain("o Edge do player fechou");
});

// 23/12/2026: Anterior sempre pulava para a música de antes.
test("Anterior volta ao começo da música, e só no comecinho vai para a de antes", async () => {
  const click = async (position: number, ago: number) => {
    invoke.mockClear();
    listeners["player-state"]({ payload: state({ position, duration: 200_000, ts: Date.now() - ago }) });
    await flushPromises();
    await w.get("[aria-label=Anterior]").trigger("click");
    return [calls("seek"), calls("prev")];
  };
  expect(await click(60_000, 0)).toEqual([1, 0]);
  expect(invoke).toHaveBeenCalledWith("seek", { positionMs: 0 });
  expect(await click(1000, 0)).toEqual([0, 1]);
  // Conta o tempo desde a última atualização do player.
  expect(await click(2500, 900)).toEqual([1, 0]);
});

test("equalizador e configurações saem do menu lateral; o EQ abre pela barra e volta", async () => {
  expect(w.get("aside").text()).not.toMatch(/Equalizador|Configurações/);
  const eq = () => w.get("footer [aria-label=Equalizador]");
  await eq().trigger("click");
  expect(nav.stack[nav.stack.length - 1].name).toBe("eq");
  await eq().trigger("click");
  expect(nav.stack).toEqual([{ name: "home" }]);
  await w.get("[aria-label='Sua conta']").trigger("click");
  await w.findAll("button").find((b) => b.text() === "Configurações")!.trigger("click");
  expect(nav.stack[nav.stack.length - 1].name).toBe("settings");
});

test("botão do EQ fica verde só com o DSP ligado e rodando", async () => {
  const green = async () => {
    w.unmount();
    w = mount(App, { attachTo: document.body });
    await flushPromises();
    return w.get("footer [aria-label=Equalizador]").classes("bg-app-accent");
  };
  expect(await green()).toBe(true);
  dspRunning = false;
  expect(await green()).toBe(false);
  [dspOn, dspRunning] = [false, true];
  expect(await green()).toBe(false);
});

test("volume mudado por atalho global aparece na barra; erro vira aviso", async () => {
  listeners.volume({ payload: 45 });
  listeners.notice({ payload: "o player ainda está conectando" });
  await flushPromises();
  expect(w.get("footer").text()).toContain("45");
  expect(w.text()).toContain("o player ainda está conectando");
});

// 27/12/2026: só um aviso com a palavra certa levava de volta à entrada; sem ele, tudo falhava com "não logado".
test("sessão vencida avisada pelo programa volta para a tela de entrada", async () => {
  loggedIn = false;
  listeners["logged-out"]({ payload: null });
  await flushPromises();
  expect(w.text()).toContain("Entrar com o Spotify");
  // Ctrl+K na entrada não pode deixar a busca aberta para depois.
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }));
  expect(nav.stack.map((r) => r.name)).toEqual(["home"]);
});

test("Ctrl+K abre a busca e Alt+← volta", async () => {
  const key = (init: KeyboardEventInit) => document.body.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  key({ key: "k", ctrlKey: true });
  await flushPromises();
  expect(w.find("[aria-label='Buscar no Spotify']").exists()).toBe(true);
  key({ key: "ArrowLeft", altKey: true });
  await flushPromises();
  expect(nav.stack.map((r) => r.name)).toEqual(["home"]);
});

test("setas na barra de progresso andam 5 s, sem passar das pontas", async () => {
  listeners["player-state"]({ payload: state({ paused: true, position: 60_000, duration: 62_000 }) });
  await flushPromises();
  const bar = w.get("[aria-label='Posição na faixa']");
  await bar.trigger("keydown", { key: "ArrowLeft" });
  await bar.trigger("keydown", { key: "ArrowRight" });
  expect(invoke.mock.calls.filter((c) => c[0] === "seek").map((c) => c[1].positionMs)).toEqual([55_000, 62_000]);
});

test("todos os botões da barra mandam o comando certo", async () => {
  const click = async (label: string, over = {}) => {
    listeners["player-state"]({ payload: state(over) });
    await flushPromises();
    invoke.mockClear();
    await w.get(`footer [aria-label='${label}']`).trigger("click");
    await flushPromises();
    return invoke.mock.calls.map((c) => [c[0], c[1]]);
  };
  expect(await click("Pausar")).toContainEqual(["pause", undefined]);
  expect(await click("Tocar", { paused: true })).toContainEqual(["resume", undefined]);
  expect(await click("Próxima")).toContainEqual(["next", undefined]);
  expect(await click("Aleatório")).toContainEqual(["set_shuffle", { on: true }]);
  expect(await click("Repetir")).toContainEqual(["set_repeat", { mode: "context" }]);
  expect(await click("Repetir", { repeat: 1 })).toContainEqual(["set_repeat", { mode: "track" }]);
  expect(await click("Repetir", { repeat: 2 })).toContainEqual(["set_repeat", { mode: "off" }]);
  expect(await click("Ver a letra no Spotify")).toContainEqual(["open_lyrics", undefined]);
  await w.get("footer [aria-label=Volume]").setValue(40);
  expect(invoke).toHaveBeenCalledWith("dsp_set_volume", { percent: 40 });
});
