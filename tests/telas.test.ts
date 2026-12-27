// Telas e peças que não tinham teste nenhum até 27/12/2026.
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.stubGlobal("IntersectionObserver", class { observe() {} disconnect() {} });

import { forget, nav, toast, type Item } from "../src/library";
import GridPage from "../src/pages/GridPage.vue";
import HomePage from "../src/pages/HomePage.vue";
import SearchPage from "../src/pages/SearchPage.vue";
import { search } from "../src/pages/searchState";
import SettingsPage from "../src/pages/SettingsPage.vue";
import { fmtTime, player } from "../src/player";
import { initTheme, setTheme, theme, THEMES } from "../src/theme";

const item = (kind: Item["kind"], n: number): Item => ({
  kind, id: `${kind}${n}`, uri: `spotify:${kind}:${n}`, name: `${kind} ${n}`, subtitle: "Ana", image: null, duration_ms: 1000, artists: [], album: null, playable: true, owner: "outra",
} as Item);
const page = (kind: Item["kind"], from = 0, next: number | null = null) => ({ items: [0, 1].map((n) => item(kind, from + n)), total: 4, next });
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
let w: VueWrapper;
let fail = "";

beforeEach(() => {
  vi.useFakeTimers();
  forget();
  fail = "";
  toast.value = null;
  nav.stack = [{ name: "home" }];
  player.state = null;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { offset: number; uris: string[]; kind: string; kinds: string }) => {
    if (cmd === fail) throw "sem rede";
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_search")
      return { tracks: page("track", a.offset, a.offset ? null : 2), artists: page("artist"), albums: page("album"), playlists: page("playlist") };
    if (cmd === "lib_playlists") return page("playlist", a.offset, a.offset ? null : 2);
    if (cmd === "lib_albums") return page("album");
    if (cmd === "lib_top") return page(a.kind === "artists" ? "artist" : "track");
    if (cmd === "lib_recent") return page("track", 10);
    if (cmd === "desktop_get") return { quit_on_close: false, autostart: false, shortcuts: { enabled: false, keys: {} }, errors: {} };
    if (cmd.startsWith("lib_")) return { items: [], total: 0, next: null };
  });
});
afterEach(() => {
  w?.unmount();
  vi.useRealTimers();
});
const button = (text: string) => w.findAll("button").find((b) => b.text() === text)!;

test("busca espera parar de digitar, mostra cada tipo e carrega mais", async () => {
  w = mount(SearchPage);
  for (const q of ["h", "ha", "halo"]) {
    await w.get("input").setValue(q);
    await vi.advanceTimersByTimeAsync(100);
  }
  await vi.advanceTimersByTimeAsync(500);
  expect(sent("lib_search").length).toBe(1);
  expect(w.findAll("li").length).toBe(2);
  await button("Mostrar mais").trigger("click");
  await flushPromises();
  expect(w.findAll("li").length).toBe(4);
  expect(w.text()).not.toContain("Mostrar mais");
  for (const [tab, name] of [["Artistas", "artist 0"], ["Álbuns", "album 0"], ["Playlists", "playlist 0"]]) {
    await button(tab).trigger("click");
    expect(w.text()).toContain(name);
  }
  await w.get("input").setValue("");
  await flushPromises();
  expect(w.text()).not.toContain("playlist 0");
});

test("busca que falha diz por quê, e a seguinte funciona", async () => {
  fail = "lib_search";
  w = mount(SearchPage);
  await w.get("input").setValue("a");
  await vi.advanceTimersByTimeAsync(500);
  expect(w.text()).toContain("sem rede");
  fail = "";
  await w.get("input").setValue("ab");
  await vi.advanceTimersByTimeAsync(500);
  expect(w.text()).not.toContain("sem rede");
  expect(w.findAll("li").length).toBe(2);
});

test("resposta atrasada de uma busca antiga não troca a atual, e sair da conta limpa a busca", async () => {
  const waiting: ((r: unknown) => void)[] = [];
  invoke.mockImplementation((cmd: string) => (cmd === "lib_search" ? new Promise((r) => waiting.push(r)) : Promise.resolve([])));
  w = mount(SearchPage);
  await w.get("input").setValue("velha");
  await vi.advanceTimersByTimeAsync(500);
  await w.get("input").setValue("nova");
  await vi.advanceTimersByTimeAsync(500);
  const result = (n: number) => ({ tracks: page("track", n), artists: page("artist"), albums: page("album"), playlists: page("playlist") });
  waiting[1](result(50));
  waiting[0](result(90));
  await flushPromises();
  expect(w.text()).toContain("track 50");
  expect(w.text()).not.toContain("track 90");
  forget();
  expect(search).toEqual({ q: "", tab: "track", result: null });
});

test("início: um bloco que falha não esconde os outros, e os cartões abrem e tocam", async () => {
  fail = "lib_recent";
  w = mount(HomePage);
  await flushPromises();
  expect(w.text()).toContain("sem rede");
  expect(w.text()).toContain("Seus artistas do mês");
  expect(w.text()).toContain("Suas mais ouvidas do mês");
  await w.get("[aria-label='Tocar artist 0']").trigger("click");
  expect(sent("play_context")).toMatchObject([{ context: "spotify:artist:0" }]);
  expect(nav.stack.length).toBe(1);
  await w.findAll("button").find((b) => b.text().startsWith("artist 0"))!.trigger("click");
  expect(nav.stack[1]).toEqual({ name: "artist", id: "artist0" });
});

test("playlists e álbuns: abre, busca dentro e avisa quando não acha", async () => {
  w = mount(GridPage, { props: { kind: "playlists" } });
  await flushPromises();
  await w.get("input").setValue("playlist 3");
  await vi.advanceTimersByTimeAsync(500);
  expect(sent("lib_playlists").map((a) => a.offset)).toEqual([0, 2]);
  expect(w.text()).toContain("playlist 3");
  expect(w.text()).not.toContain("playlist 0");
  await w.get("input").setValue("zzz");
  expect(w.text()).toContain("Nada encontrado");
  w.unmount();
  w = mount(GridPage, { props: { kind: "albums" } });
  await flushPromises();
  await w.findAll("button").find((b) => b.text().startsWith("album 1"))!.trigger("click");
  expect(nav.stack[1]).toEqual({ name: "album", id: "album1" });
});

test("configurações: tema, link do Spotify e registro", async () => {
  w = mount(SettingsPage);
  await flushPromises();
  for (const t of THEMES) {
    await button(t.label).trigger("click");
    expect([...document.documentElement.classList].filter((c) => c.startsWith("theme-"))).toEqual([`theme-${t.id}`]);
  }
  setTheme("modrinth-oled");
  theme.value = "modrinth-dark";
  initTheme();
  expect(theme.value).toBe("modrinth-oled");
  localStorage.setItem("theme", "não existe mais");
  initTheme();
  expect(theme.value).toBe("modrinth-dark");

  const link = w.get("input[placeholder^=https]");
  expect(button("Tocar").attributes("disabled")).toBeDefined();
  fail = "play_uri";
  await link.setValue("https://open.spotify.com/track/x");
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(toast.value).toEqual({ text: "sem rede", error: true });
  expect((link.element as HTMLInputElement).value).toContain("https");
  fail = "";
  await w.get("form").trigger("submit");
  await flushPromises();
  expect((link.element as HTMLInputElement).value).toBe("");
  await button("Abrir a pasta").trigger("click");
  expect(sent("open_log").length).toBe(1);
});

test("tempo da música", () => {
  expect([0, 999, 59_999, 60_000, 3_725_000, -5].map(fmtTime)).toEqual(["0:00", "0:00", "0:59", "1:00", "62:05", "0:00"]);
});
