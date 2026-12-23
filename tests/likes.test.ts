import { mount } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { nextTick } from "vue";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import TrackList from "../src/components/TrackList.vue";
import { checkLikes, forget, isLiked, likes, songOf, toggleLike, type Item } from "../src/library";
import { player } from "../src/player";

const uri = (n: number | string) => `spotify:track:${n}`;
const track = (n: number, over: Partial<Item> = {}): Item => ({
  kind: "track", id: `${n}`, uri: uri(n), name: `Faixa ${n}`, subtitle: "", image: null, duration_ms: 1000, artists: [], album: null, playable: true, ...over,
});
const song = (n: number) => songOf(track(n));
const none = { items: [], total: 0, next: null };
const asked = () => invoke.mock.calls.filter((c) => c[0] === "lib_are_liked").map((c) => c[1].uris as string[]);
const settle = () => vi.advanceTimersByTimeAsync(100);

beforeEach(() => {
  vi.useFakeTimers();
  forget();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => cmd === "lib_are_liked" ? a.uris.map((u) => u === uri(2)) : cmd === "lib_liked" ? none : undefined);
  player.state = null;
});

// Consulta pendente de um teste não pode sobrar para o próximo (o relógio falso é trocado).
afterEach(settle);

test("consulta em lotes de no máximo 40, sem repetir", async () => {
  checkLikes(Array.from({ length: 100 }, (_, i) => song(i)));
  checkLikes([song(1), { ...song(1), uri: "spotify:episode:x" }, { ...song(1), uri: "spotify:local:y" }]);
  await settle();
  expect(asked().map((u) => u.length)).toEqual([40, 40, 20]);
  expect([likes.get(uri(2)), likes.get(uri(3))]).toEqual([true, false]);
  checkLikes([song(1)]);
  await settle();
  expect(asked().length).toBe(3);
});

test("curtir muda na hora e volta atrás se o Spotify recusar", async () => {
  likes.set(uri(1), false);
  invoke.mockRejectedValueOnce("sem rede");
  const p = toggleLike(song(1));
  expect(likes.get(uri(1))).toBe(true);
  await p;
  expect(likes.get(uri(1))).toBe(false);
});

test("clique durante a consulta vale mais que a resposta", async () => {
  likes.set(uri(1), false);
  let answer = (_: boolean[]) => {};
  invoke.mockImplementationOnce(async () => none).mockImplementationOnce(() => new Promise((r) => (answer = r)));
  checkLikes([song(1)], true);
  await settle();
  await toggleLike(song(1));
  answer([false]);
  await settle();
  expect(likes.get(uri(1))).toBe(true);
});

test("falha na consulta não quebra a lista e pode ser refeita", async () => {
  invoke.mockImplementationOnce(async () => none).mockRejectedValueOnce("429");
  checkLikes(Array.from({ length: 80 }, (_, i) => song(i)));
  await settle();
  expect([asked().length, likes.size]).toEqual([1, 0]);
  checkLikes([song(2)]);
  await settle();
  expect(likes.get(uri(2))).toBe(true);
});

test("coração da linha curte sem tocar a música", async () => {
  const w = mount(TrackList, { props: { items: [track(1)] } });
  await settle();
  const heart = w.get("[aria-label=Curtir]");
  await heart.trigger("click");
  await heart.trigger("dblclick");
  expect(invoke).toHaveBeenCalledWith("lib_set_liked", { uris: [uri(1)], liked: true });
  expect(invoke.mock.calls.some((c) => String(c[0]).startsWith("play"))).toBe(false);
  expect(w.find("[aria-label='Remover das curtidas']").exists()).toBe(true);
});

test("na tela de curtidas não consulta, e carregar mais não desfaz o que foi descurtido", async () => {
  const w = mount(TrackList, { props: { items: [track(1)], allLiked: true } });
  await toggleLike(song(1));
  await w.setProps({ items: [track(1), track(5)] });
  await nextTick();
  await settle();
  expect([likes.get(uri(1)), likes.get(uri(5)), asked().length]).toEqual([false, true, 0]);
});

// 23/12/2026: "Set The Tone" tocando e curtida, mas na playlist (outro URI) sem coração e sem o verde.
const inPlaylist = track(10, { name: "Set The Tone", subtitle: "aespa", duration_ms: 202_000 });
const inLiked = track(20, { name: "Set the Tone", subtitle: "aespa", duration_ms: 202_900 });
const otherSong = track(30, { name: "Set The Tone", subtitle: "aespa", duration_ms: 150_000 });
const play = (uri: string) => {
  player.state = {
    device_id: "d", ready: true, active: true, paused: false, position: 0, duration: 202_500, shuffle: false, repeat: 0, ts: 0,
    track: { uri, name: "Set The Tone", artists: "aespa", album: null, image: null },
  };
};

test("música curtida em outra versão mostra o coração, e descurtir remove a versão curtida", async () => {
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) =>
    cmd === "lib_are_liked" ? a.uris.map(() => false) : cmd === "lib_liked" ? { items: [inLiked], total: 1, next: null } : undefined);
  const w = mount(TrackList, { props: { items: [inPlaylist, otherSong] } });
  await settle();
  expect([isLiked(songOf(inPlaylist)), isLiked(songOf(otherSong))]).toEqual([true, false]);
  await w.get("li [aria-label='Remover das curtidas']").trigger("click");
  await settle();
  expect(invoke).toHaveBeenCalledWith("lib_set_liked", { uris: [uri(10), uri(20)], liked: false });
  expect(isLiked(songOf(inPlaylist))).toBe(false);
});

test("a música tocando fica verde na lista mesmo com outro URI", async () => {
  const w = mount(TrackList, { props: { items: [inPlaylist, otherSong, track(1)] } });
  const green = () => w.findAll("li").map((l) => l.find(".truncate.font-medium").classes("text-app-accent"));
  play(uri(99));
  await nextTick();
  expect(green()).toEqual([true, false, false]);
  // Com o URI exato na lista, só ele.
  play(uri(30));
  await nextTick();
  expect(green()).toEqual([false, true, false]);
});

test("a lista de curtidas é lida uma vez só, página por página", async () => {
  invoke.mockImplementation(async (cmd: string, a: { uris: string[]; offset: number }) =>
    cmd === "lib_are_liked" ? a.uris.map(() => false) : cmd === "lib_liked" ? { ...none, next: a.offset < 100 ? a.offset + 50 : null } : undefined);
  checkLikes([song(1)]);
  checkLikes([song(3)]);
  await vi.advanceTimersByTimeAsync(5000);
  checkLikes([song(4)]);
  await vi.advanceTimersByTimeAsync(120_000);
  expect(invoke.mock.calls.filter((c) => c[0] === "lib_liked").map((c) => c[1].offset)).toEqual([0, 50, 100]);
});

// 23/12/2026: cada abertura do app relia todas as curtidas, e a cota do Spotify acabou.
const pagesRead = () => invoke.mock.calls.filter((c) => c[0] === "lib_liked").map((c) => c[1].offset);
let library: Item[] = [];
const serveLibrary = () =>
  invoke.mockImplementation(async (cmd: string, a: { uris: string[]; offset: number }) =>
    cmd === "lib_are_liked" ? a.uris.map(() => false)
    : cmd === "lib_liked" ? { items: library.slice(a.offset, a.offset + 50), total: library.length, next: a.offset + 50 < library.length ? a.offset + 50 : null }
    : undefined);
/** Abre o app de novo: a memória zera, o que está guardado fica. */
async function reopen() {
  const saved = localStorage.getItem("liked-index");
  forget();
  if (saved) localStorage.setItem("liked-index", saved);
  invoke.mockClear();
  checkLikes([song(999)]);
  await vi.advanceTimersByTimeAsync(120_000);
}

test("abrir o app de novo só lê a primeira página das curtidas", async () => {
  library = Array.from({ length: 120 }, (_, i) => track(100 + i));
  serveLibrary();
  await reopen();
  expect(pagesRead()).toEqual([0, 50, 100]);
  library = [track(1), ...library];
  await reopen();
  expect(pagesRead()).toEqual([0]);
  expect([likes.get(uri(1)), likes.get(uri(219))]).toEqual([true, true]);
  // Curtir e descurtir aqui também não obriga a ler tudo.
  await toggleLike(song(219));
  await toggleLike(song(999));
  library = [track(999), ...library.slice(0, -1)];
  await reopen();
  expect(pagesRead()).toEqual([0]);
  expect(likes.get(uri(219))).toBe(undefined);
  // Descurtida fora daqui, longe do topo: aí sim lê tudo.
  library = library.filter((i) => i.uri !== uri(200));
  await reopen();
  expect(pagesRead()).toEqual([0, 50, 100]);
  expect(likes.get(uri(200))).toBe(undefined);
});

test("abrir e fechar logo não lê a lista toda", async () => {
  library = Array.from({ length: 120 }, (_, i) => track(100 + i));
  serveLibrary();
  checkLikes([song(1)]);
  await vi.advanceTimersByTimeAsync(30_000);
  expect(pagesRead()).toEqual([0]);
});

// 23/12/2026: com a cota de consultar curtidas esgotada, o coração sumia da busca e de todas as listas.
test("sem conseguir consultar, o coração continua lá e curte", async () => {
  let fail = (_: string) => {};
  invoke.mockImplementation((cmd: string) =>
    cmd === "lib_are_liked" ? new Promise((_, no) => (fail = no)) : cmd === "lib_liked" ? Promise.reject("cota") : Promise.resolve());
  const w = mount(TrackList, { props: { items: [track(1), track(2, { uri: "spotify:local:x" })] } });
  await settle();
  expect(w.find("[aria-label=Curtir]").exists()).toBe(false);
  fail("a cota do Spotify acabou");
  await settle();
  // Arquivo local não pode ser curtido.
  expect(w.findAll("[aria-label=Curtir]").length).toBe(1);
  await w.get("[aria-label=Curtir]").trigger("click");
  await settle();
  expect(invoke).toHaveBeenCalledWith("lib_set_liked", { uris: [uri(1)], liked: true });
  expect(w.find("[aria-label='Remover das curtidas']").exists()).toBe(true);
});

test("curtir sem saber o estado volta a desconhecido se o Spotify recusar", async () => {
  invoke.mockRejectedValue("cota");
  await toggleLike(song(1));
  expect(likes.has(uri(1))).toBe(false);
});
