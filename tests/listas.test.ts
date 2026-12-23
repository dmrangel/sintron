import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import CardGrid from "../src/components/CardGrid.vue";
import { forget, matches, profile, type Item } from "../src/library";
import CollectionPage from "../src/pages/CollectionPage.vue";
import QueuePage from "../src/pages/QueuePage.vue";
import { player } from "../src/player";
import { newOrder, setSource } from "../src/queue";

const uri = (n: number | string) => `spotify:track:${n}`;
const track = (n: number, name = `Faixa ${n}`): Item => ({
  kind: "track", id: `${n}`, uri: uri(n), name, subtitle: "Beyoncé", image: null, duration_ms: 1000, artists: [], album: null, playable: true,
});
const playlist = (owner: string): Item => ({ ...track(0, `De ${owner}`), kind: "playlist", id: owner, uri: `spotify:playlist:${owner}`, owner });
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
let queue: Item[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  forget();
  setSource([]);
  profile.value = { id: "eu", name: "Ana", image: null };
  queue = [2, 3, 4].map((n) => track(n));
  player.state = {
    device_id: "d", ready: true, active: true, paused: false, position: 5000, duration: 100_000, shuffle: false, repeat: 0, ts: Date.now(),
    track: { uri: uri(1), name: "Faixa 1", artists: "Beyoncé", album: null, image: null },
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[]; offset: number }) => {
    if (cmd === "lib_queue") return { current: track(1), next: queue };
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_playlist_items") return { items: a.offset ? [track(9, "Halo")] : [track(1), track(2)], total: 3, next: a.offset ? null : 100 };
    if (cmd === "lib_liked") return { items: [], total: 0, next: null };
  });
});

test("busca ignora acento e maiúscula e procura em nome e artista", () => {
  expect(matches(track(1, "Déjà Vu"), "deja beyonce")).toBe(true);
  expect(matches(track(1, "Déjà Vu"), "halo")).toBe(false);
});

test("buscar na playlist carrega o que falta e tocar segue pela lista inteira", async () => {
  const w = mount(CollectionPage, { props: { route: { name: "playlist", item: playlist("eu") } } });
  await flushPromises();
  expect(sent("lib_playlist_items").length).toBe(1);
  await w.get("input[type=search]").setValue("halo");
  await vi.advanceTimersByTimeAsync(1000);
  expect(w.findAll("li").map((l) => l.text())).toEqual([expect.stringContaining("Halo")]);
  expect(w.text()).toContain("1 encontrada");
  await w.get("[aria-label='Tocar Halo']").trigger("click");
  expect(sent("play_context")).toEqual([{ context: "spotify:playlist:eu", start: uri(9) }]);
});

test("mover na fila manda a ordem nova uma vez, do ponto atual da música", async () => {
  setSource([1, 2, 3, 4, 5, 6].map(uri));
  const w = mount(QueuePage);
  await flushPromises();
  const grip = () => w.get("[aria-label='Mover Faixa 4']");
  await grip().trigger("keydown", { key: "ArrowUp" });
  await grip().trigger("keydown", { key: "ArrowUp" });
  await vi.advanceTimersByTimeAsync(1000);
  expect(sent("play_tracks").map((a) => a.uris)).toEqual([[1, 4, 2, 3, 5, 6].map(uri)]);
  expect(sent("play_tracks")[0].positionMs).toBeGreaterThanOrEqual(6000);
  expect(sent("pause").length).toBe(0);
});

test("arrastar pela alça move a linha e a troca de faixa no meio não desfaz", async () => {
  const w = mount(QueuePage, { attachTo: document.body });
  await flushPromises();
  const names = () => w.findAll("ul")[1].findAll(".truncate.font-medium").map((e) => e.text());
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const i = [...(this.parentElement?.children ?? [])].indexOf(this);
    return { top: i * 50, bottom: i * 50 + 50 } as DOMRect;
  });
  await w.get("[aria-label='Mover Faixa 2']").trigger("pointerdown", { button: 0 });
  window.dispatchEvent(new MouseEvent("pointermove", { clientY: 120 }));
  player.state = { ...player.state!, track: { ...player.state!.track!, uri: uri(3) } };
  await vi.advanceTimersByTimeAsync(3000);
  expect(names()).toEqual(["Faixa 3", "Faixa 4", "Faixa 2"]);
  expect(sent("play_tracks").length).toBe(0);
  window.dispatchEvent(new MouseEvent("pointerup"));
  await vi.advanceTimersByTimeAsync(1000);
  expect(sent("play_tracks")[0].uris).toEqual([3, 4, 2].map(uri));
  vi.restoreAllMocks();
  w.unmount();
});

test("ordem nova: resto da lista de origem, sem repetir, até 100", () => {
  const from = Array.from({ length: 150 }, (_, i) => `${i}`);
  expect(newOrder("0", ["2", "1"], from, false).slice(0, 5)).toEqual(["0", "2", "1", "3", "4"]);
  expect(newOrder("0", ["2", "1"], from, false).length).toBe(100);
  // Tocando uma música posta à mão, a lista continua depois; fila de outro lugar não ganha nada.
  expect(newOrder("x", ["2", "1"], from, false).slice(0, 4)).toEqual(["x", "2", "1", "3"]);
  expect(newOrder("x", ["b", "a"], from, false)).toEqual(["x", "b", "a"]);
  // "40" foi posta na fila à mão: 3 a 39 continuam vindo depois.
  expect(newOrder("0", ["40", "1", "2"], from, false).slice(0, 6)).toEqual(["0", "40", "1", "2", "3", "4"]);
  const shuffled = newOrder("7", ["40", "3"], from.slice(0, 50), true);
  expect([shuffled.slice(0, 3), new Set(shuffled).size]).toEqual([["7", "40", "3"], 50]);
});

test("salvar aparece só em playlist de outra pessoa (remover a própria seria apagar)", async () => {
  const w = mount(CardGrid, { props: { items: [playlist("eu"), playlist("outra")], savable: true } });
  await vi.advanceTimersByTimeAsync(100);
  expect(sent("lib_are_liked")).toEqual([{ uris: ["spotify:playlist:outra"] }]);
  const save = w.findAll("[aria-label='Salvar na biblioteca']");
  expect(save.length).toBe(1);
  await save[0].trigger("click");
  expect(sent("lib_set_liked")).toEqual([{ uris: ["spotify:playlist:outra"], liked: true }]);
});
