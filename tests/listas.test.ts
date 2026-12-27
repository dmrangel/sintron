import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { nextTick } from "vue";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import CardGrid from "../src/components/CardGrid.vue";
import { forget, likes, matches, profile, type Item } from "../src/library";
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
// Uma fila de outro teste ainda montada também reagiria à troca de faixa.
enableAutoUnmount(afterEach);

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
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ top: 0, bottom: 150, height: 150 } as DOMRect);
  const held = () => w.findAll("li").filter((l) => l.classes("held"));
  const row = w.findAll("ul")[1].findAll("li")[0].element;
  await w.get("[aria-label='Mover Faixa 2']").trigger("pointerdown", { button: 0, clientY: 25 });
  window.dispatchEvent(new MouseEvent("pointermove", { clientY: 120 }));
  await nextTick();
  // A linha segurada fica destacada, segue o mouse (95 px) e é a mesma linha, não uma recriada.
  expect(held().map((l) => l.text())).toEqual([expect.stringContaining("Faixa 2")]);
  expect(held()[0].element).toBe(row);
  expect(held()[0].attributes("style")).toContain("translateY(-5px)");
  player.state = { ...player.state!, track: { ...player.state!.track!, uri: uri(3) } };
  await vi.advanceTimersByTimeAsync(3000);
  expect(names()).toEqual(["Faixa 3", "Faixa 4", "Faixa 2"]);
  expect(sent("play_tracks").length).toBe(0);
  window.dispatchEvent(new MouseEvent("pointerup"));
  await nextTick();
  expect(held().length).toBe(0);
  await vi.advanceTimersByTimeAsync(1000);
  expect(sent("play_tracks")[0].uris).toEqual([3, 4, 2].map(uri));
  vi.restoreAllMocks();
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

// 23/12/2026: a cota do perfil acabou e o coração sumiu das playlists da busca.
test("sem o perfil dá para salvar playlist, mas nunca remover (pode ser própria)", async () => {
  profile.value = null;
  const w = mount(CardGrid, { props: { items: [playlist("outra")], savable: true } });
  await vi.advanceTimersByTimeAsync(100);
  await w.get("[aria-label='Salvar na biblioteca']").trigger("click");
  await flushPromises();
  await w.get("[aria-label='Remover da biblioteca']").trigger("click");
  await flushPromises();
  expect(sent("lib_set_liked")).toEqual([{ uris: ["spotify:playlist:outra"], liked: true }]);
});

// 23/12/2026: medido na prévia, a linha aparecia no lugar 1 e a lista a considerava no lugar 0.
test("o lugar é o do centro da linha segurada, mesmo pega pela beirada", async () => {
  const w = mount(QueuePage, { attachTo: document.body });
  await flushPromises();
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ top: 0, bottom: 150, height: 150 } as DOMRect);
  const order = () => w.findAll("ul")[1].findAll("li").map((l) => l.text().match(/Faixa \d/)![0].slice(-1)).join("");
  // Pega a 3ª linha pelo topo (y=101) e sobe 60 px: a linha está em 40, mais perto do lugar 1 (50) que do 0.
  await w.get("[aria-label='Mover Faixa 4']").trigger("pointerdown", { button: 0, clientY: 101 });
  window.dispatchEvent(new MouseEvent("pointermove", { clientY: 41 }));
  await nextTick();
  expect(order()).toBe("243");
  window.dispatchEvent(new MouseEvent("pointerup"));
  vi.restoreAllMocks();
});

test("segurar sem mover não deixa a fila recarregar nem enviar no meio do gesto", async () => {
  const w = mount(QueuePage, { attachTo: document.body });
  await flushPromises();
  await w.get("[aria-label='Mover Faixa 4']").trigger("keydown", { key: "ArrowUp" });
  await w.get("[aria-label='Mover Faixa 3']").trigger("pointerdown", { button: 0, clientY: 0 });
  await vi.advanceTimersByTimeAsync(5000);
  expect([sent("play_tracks").length, sent("lib_queue").length]).toEqual([0, 1]);
  window.dispatchEvent(new MouseEvent("pointerup"));
  await vi.advanceTimersByTimeAsync(1000);
  expect(sent("play_tracks").map((a) => a.uris)).toEqual([[1, 2, 4, 3].map(uri)]);
  await vi.advanceTimersByTimeAsync(2000);
  expect(sent("lib_queue").length).toBe(2);
});

// 23/12/2026: soltar a música onde ela já estava mandava a fila de novo e dava um corte no som.
test("fila que termina na mesma ordem não é enviada nem recarregada", async () => {
  const w = mount(QueuePage, { attachTo: document.body });
  await flushPromises();
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ top: 0, bottom: 150, height: 150 } as DOMRect);
  const dragTo = async (...ys: number[]) => {
    await w.get("[aria-label='Mover Faixa 2']").trigger("pointerdown", { button: 0, clientY: 25 });
    for (const clientY of ys) {
      window.dispatchEvent(new MouseEvent("pointermove", { clientY }));
      await nextTick();
    }
    window.dispatchEvent(new MouseEvent("pointerup"));
    await vi.advanceTimersByTimeAsync(3000);
  };
  const counts = () => [sent("play_tracks").length, sent("lib_queue").length];
  await dragTo(30);
  await dragTo(120, 25);
  expect(counts()).toEqual([0, 1]);
  // Devolver antes do envio também cancela o que estava para ser enviado.
  await w.get("[aria-label='Mover Faixa 4']").trigger("keydown", { key: "ArrowUp" });
  await w.get("[aria-label='Mover Faixa 4']").trigger("keydown", { key: "ArrowDown" });
  await vi.advanceTimersByTimeAsync(3000);
  expect(counts()).toEqual([0, 1]);
  // Mudou de verdade: envia.
  await dragTo(120);
  expect(sent("play_tracks").map((a) => a.uris)).toEqual([[1, 3, 4, 2].map(uri)]);
  vi.restoreAllMocks();
});

test("faixa trocou durante o gesto que não mudou nada: a fila é relida ao soltar", async () => {
  const w = mount(QueuePage, { attachTo: document.body });
  await flushPromises();
  await w.get("[aria-label='Mover Faixa 3']").trigger("pointerdown", { button: 0, clientY: 0 });
  player.state = { ...player.state!, track: { ...player.state!.track!, uri: uri(2) } };
  await vi.advanceTimersByTimeAsync(3000);
  expect(sent("lib_queue").length).toBe(1);
  window.dispatchEvent(new MouseEvent("pointerup"));
  await vi.advanceTimersByTimeAsync(3000);
  expect([sent("play_tracks").length, sent("lib_queue").length]).toEqual([0, 2]);
});

// 27/12/2026: tocar as curtidas mandava só as 50 já lidas, e uma do fim da página, só as 2 ou 3 seguintes.
const likedPages = (cmd: string, a: { offset: number; uris: string[] }) => {
  if (cmd === "lib_are_liked") return a.uris.map(() => false);
  if (cmd !== "lib_liked") return;
  const items = Array.from({ length: 50 }, (_, i) => track(1000 + a.offset + i));
  return { items, total: 300, next: a.offset + 50 < 300 ? a.offset + 50 : null };
};
test("tocar as curtidas manda 100 músicas, não só as que estão na tela", async () => {
  invoke.mockImplementation(async (cmd, a) => likedPages(cmd as string, a));
  const w = mount(CollectionPage, { props: { route: { name: "liked" } } });
  await flushPromises();
  await w.get("[aria-label='Tocar Faixa 1047']").trigger("click");
  await flushPromises();
  const uris = sent("play_tracks")[0].uris;
  expect([uris.length, uris[0]]).toEqual([100, uri(1047)]);
  await w.findAll("button").find((b) => b.text() === "Tocar")!.trigger("click");
  await flushPromises();
  expect(sent("play_tracks")[1].uris.length).toBe(100);
});

test("descurtir na lista aberta não faz a página seguinte pular músicas", async () => {
  invoke.mockImplementation(async (cmd, a) => likedPages(cmd as string, a));
  const w = mount(CollectionPage, { props: { route: { name: "liked" } } });
  await flushPromises();
  for (const n of [1003, 1004]) likes.set(uri(n), false);
  await w.get("[aria-label='Tocar Faixa 1049']").trigger("click");
  await flushPromises();
  // 2 saíram: a página seguinte começa em 48, e a outra em 98.
  expect(sent("lib_liked").map((a) => a.offset).filter((o) => o)).toEqual([48, 98]);
});

test("clicar na música atual da fila só pausa, e numa da fila continua pela lista", async () => {
  const w = mount(QueuePage);
  await flushPromises();
  await w.get("[aria-label='Tocar Faixa 1']").trigger("click");
  await flushPromises();
  expect(sent("play_tracks")).toEqual([]);
  expect(sent("pause").length).toBe(1);
  setSource(Array.from({ length: 30 }, (_, i) => uri(i + 1)));
  await w.get("[aria-label='Tocar Faixa 3']").trigger("click");
  await flushPromises();
  expect(sent("play_tracks")[0].uris).toEqual(Array.from({ length: 28 }, (_, i) => uri(i + 3)));
});

test("dois cliques na capa tocam uma vez", async () => {
  const w = mount(CollectionPage, { props: { route: { name: "playlist", item: playlist("eu") } } });
  await flushPromises();
  const cover = w.get("[aria-label='Tocar Faixa 1']");
  await cover.trigger("click", { detail: 1 });
  await cover.trigger("click", { detail: 2 });
  await cover.trigger("dblclick");
  await flushPromises();
  expect(sent("play_context").length).toBe(1);
  await w.get("li").trigger("dblclick");
  await flushPromises();
  expect(sent("play_context").length).toBe(2);
});
