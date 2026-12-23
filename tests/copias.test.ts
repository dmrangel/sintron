import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.stubGlobal("IntersectionObserver", class { observe() {} disconnect() {} });

import spotifyRs from "../src-tauri/src/spotify.rs?raw";
import App from "../src/App.vue";
import { copyNotice, saveCopy } from "../src/copies";
import { cached, forget, go, likes, nav, songOf, toggleLike, type Item } from "../src/library";

const QUOTA = "a cota do Spotify para esta parte do app acabou; ela volta em até 19 h";
const track = (n: number): Item => ({
  kind: "track", id: `${n}`, uri: `spotify:track:${n}`, name: `Faixa ${n}`, subtitle: "aespa", image: null, duration_ms: 1000, artists: [], album: null, playable: true,
});
const album = { ...track(9), kind: "album" as const, uri: "spotify:album:9", name: "Armageddon" };
const page = (...items: Item[]) => ({ items, total: items.length, next: null });
let failure = "";
let w: VueWrapper;

/** Abre o app de novo: a memória zera, o que está guardado fica. */
async function reopen() {
  w?.unmount();
  const saved = Object.entries({ ...localStorage });
  forget();
  saved.forEach(([k, v]) => localStorage.setItem(k, String(v)));
  nav.stack = [{ name: "home" }];
  w = mount(App, { attachTo: document.body });
  await flushPromises();
}
const visit = async (r: Parameters<typeof go>[0]) => {
  go(r);
  await flushPromises();
};

beforeEach(async () => {
  failure = "";
  forget();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => {
    if (cmd === "app_status") return { client_id: "c", logged_in: true, device_ready: true, needs_relogin: false, redirect_uri: "" };
    if (cmd === "dsp_get") return { volume: 100, enabled: true };
    if (cmd === "dsp_status") return { running: true };
    if (cmd === "lib_set_liked") return;
    if (cmd.startsWith("lib_") && failure) throw failure;
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_profile") return { id: "eu", name: "Ana", image: null };
    if (cmd === "lib_album") return { info: album, page: page(track(5)) };
    if (cmd === "lib_top") return page();
    if (cmd.startsWith("lib_")) return page(track(1), track(2));
  });
  await reopen();
});
afterEach(() => w.unmount());

// 23/12/2026: a cota acabou por 19 h e só a tela de playlists abria.
test("sem cota, as telas já vistas abrem com o que foi guardado e um aviso", async () => {
  await visit({ name: "liked" });
  await visit({ name: "album", id: "9" });
  expect(w.find("[role=note]").exists()).toBe(false);
  failure = QUOTA;
  await reopen();
  expect(w.text()).toContain("Faixa 1");
  expect(w.get("[role=note]").text()).toContain("volta em até 19 h");
  await visit({ name: "liked" });
  expect(w.text()).toContain("Faixa 2");
  expect(w.get("[role=note]").text()).toContain("guardado em");
  await visit({ name: "album", id: "9" });
  expect(w.get("h1").text()).toBe("Armageddon");
  // Tela sem cópia: o erro de sempre, sem o aviso da anterior.
  await visit({ name: "albums" });
  expect(w.find("[role=note]").exists()).toBe(false);
  expect(w.text()).toContain(QUOTA);
  // A cota voltou: dados novos e nenhum aviso.
  failure = "";
  await visit({ name: "liked" });
  expect(w.text()).toContain("Faixa 1");
  expect(w.find("[role=note]").exists()).toBe(false);
});

test("outros erros não viram cópia", async () => {
  await cached("x", async () => 1, 0);
  await expect(cached("x", () => Promise.reject("não encontrado"), 0)).rejects.toBe("não encontrado");
  await expect(cached("x", () => Promise.reject(QUOTA), 0)).resolves.toBe(1);
});

test("o aviso do Rust continua sendo reconhecido", () => {
  expect(spotifyRs).toContain("a cota do Spotify para esta parte");
  expect(spotifyRs).toContain("o Spotify pediu uma pausa");
});

test("descurtir tira da cópia, e sair da conta apaga tudo", async () => {
  await visit({ name: "liked" });
  likes.set(track(1).uri, true);
  await toggleLike(songOf(track(1)));
  failure = QUOTA;
  await reopen();
  await visit({ name: "liked" });
  expect(w.text()).not.toContain("Faixa 1");
  expect(w.text()).toContain("Faixa 2");
  forget();
  expect(Object.keys(localStorage).filter((k) => k.startsWith("copy:"))).toEqual([]);
  expect(copyNotice.value).toBe(null);
});

test("cópias têm limite de espaço: saem as mais antigas", () => {
  vi.useFakeTimers();
  for (let n = 0; n < 5; n++) {
    vi.advanceTimersByTime(1000);
    saveCopy(`grande:${n}`, "x".repeat(900_000));
  }
  vi.useRealTimers();
  expect(Object.keys(localStorage).filter((k) => k.startsWith("copy:grande")).sort()).toEqual(["copy:grande:2", "copy:grande:3", "copy:grande:4"]);
});
