import { mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import { nextTick } from "vue";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import TrackList from "../src/components/TrackList.vue";
import { checkLikes, forget, likes, toggleLike, type Item } from "../src/library";

const uri = (n: number | string) => `spotify:track:${n}`;
const track = (n: number): Item => ({
  kind: "track", id: `${n}`, uri: uri(n), name: `Faixa ${n}`, subtitle: "", image: null, duration_ms: 1000, artists: [], album: null, playable: true,
});
const asked = () => invoke.mock.calls.filter((c) => c[0] === "lib_are_liked").map((c) => c[1].uris as string[]);
const settle = () => vi.advanceTimersByTimeAsync(100);

beforeEach(() => {
  vi.useFakeTimers();
  forget();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => (cmd === "lib_are_liked" ? a.uris.map((u) => u === uri(2)) : undefined));
});

test("consulta em lotes de no máximo 40, sem repetir", async () => {
  checkLikes(Array.from({ length: 100 }, (_, i) => uri(i)));
  checkLikes([uri(1), "spotify:episode:x", "spotify:local:y"]);
  await settle();
  expect(asked().map((u) => u.length)).toEqual([40, 40, 20]);
  expect([likes.get(uri(2)), likes.get(uri(3))]).toEqual([true, false]);
  checkLikes([uri(1)]);
  await settle();
  expect(asked().length).toBe(3);
});

test("curtir muda na hora e volta atrás se o Spotify recusar", async () => {
  likes.set(uri(1), false);
  invoke.mockRejectedValueOnce("sem rede");
  const p = toggleLike(uri(1));
  expect(likes.get(uri(1))).toBe(true);
  await p;
  expect(likes.get(uri(1))).toBe(false);
});

test("clique durante a consulta vale mais que a resposta", async () => {
  likes.set(uri(1), false);
  let answer = (_: boolean[]) => {};
  invoke.mockImplementationOnce(() => new Promise((r) => (answer = r)));
  checkLikes([uri(1)], true);
  await settle();
  await toggleLike(uri(1));
  answer([false]);
  await settle();
  expect(likes.get(uri(1))).toBe(true);
});

test("falha na consulta não quebra a lista e pode ser refeita", async () => {
  invoke.mockRejectedValueOnce("429");
  checkLikes(Array.from({ length: 80 }, (_, i) => uri(i)));
  await settle();
  expect([asked().length, likes.size]).toEqual([1, 0]);
  checkLikes([uri(2)]);
  await settle();
  expect(likes.get(uri(2))).toBe(true);
});

test("coração da linha curte sem tocar a música", async () => {
  const w = mount(TrackList, { props: { items: [track(1)] } });
  await settle();
  const heart = w.get("[aria-label=Curtir]");
  await heart.trigger("click");
  await heart.trigger("dblclick");
  expect(invoke).toHaveBeenCalledWith("lib_set_liked", { uri: uri(1), liked: true });
  expect(invoke.mock.calls.some((c) => String(c[0]).startsWith("play"))).toBe(false);
  expect(w.find("[aria-label='Remover das curtidas']").exists()).toBe(true);
});

test("na tela de curtidas não consulta, e carregar mais não desfaz o que foi descurtido", async () => {
  const w = mount(TrackList, { props: { items: [track(1)], allLiked: true } });
  await toggleLike(uri(1));
  await w.setProps({ items: [track(1), track(5)] });
  await nextTick();
  await settle();
  expect([likes.get(uri(1)), likes.get(uri(5)), asked().length]).toEqual([false, true, 0]);
});
