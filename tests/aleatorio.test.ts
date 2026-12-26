// Aleatório inteligente (26/12/2026).
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { forget, songOf, toast, type Item } from "../src/library";
import CollectionPage from "../src/pages/CollectionPage.vue";
import { player } from "../src/player";
import { smartOrder, spread } from "../src/smart";

const track = (n: number | string, artist = `Artista ${n}`, more: Partial<Item> = {}): Item => ({
  kind: "track", id: `${n}`, uri: `spotify:track:${n}`, name: `Faixa ${n}`, subtitle: artist, image: null, duration_ms: 1000,
  artists: [{ id: artist, name: artist }], album: null, playable: true, ...more,
});
const range = (n: number) => Array.from({ length: n }, (_, i) => i);
const touching = (artists: string[]) => artists.filter((a, i) => i && a === artists[i - 1]).length;
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

test("o mesmo artista nunca toca duas vezes seguidas, se der para evitar", () => {
  for (let run = 0; run < 200; run++) {
    // De listas variadas até o limite: um artista com metade mais uma.
    const n = 1 + (run % 12);
    const list = [...range(n).map(() => ({ artist: "A" })), ...range(n - 1).map((i) => ({ artist: `B${i % 3}` }))].sort(() => Math.random() - 0.5);
    const out = spread(list);
    expect(out.length).toBe(list.length);
    expect(touching(out.map((t) => t.artist))).toBe(0);
  }
  expect(spread([{ artist: "A" }, { artist: "B" }], ["A"])[0].artist).toBe("B");
  expect(spread([{ artist: "A" }, { artist: "A" }]).length).toBe(2);
});

test("as que tocaram há pouco ficam no fim, a mais recente por último", () => {
  const items = range(10).map((n) => track(n));
  // A 7 tocou por último, em outra versão da mesma música.
  const recent = [{ ...songOf(items[7]), uri: "spotify:track:outra" }, songOf(items[3])];
  expect(smartOrder(items, recent, []).uris.slice(-2)).toEqual([items[3].uri, items[7].uri]);
});

test("mistura só curtidas novas de artistas da lista", () => {
  const items = range(20).map((n) => track(n, n % 2 ? "Tyler, The Creator" : "Ana"));
  const liked = [
    track("boa", "Tyler, The Creator, Kali Uchis"), track("repetida", "Ana", { name: "Faixa 0" }), track("ouvida", "Ana"),
    track("alheia", "Outro"), track("parecida", "Anabela"), track("local", "Ana", { uri: "spotify:local:x" }),
  ].map(songOf);
  const r = smartOrder(items, [liked[2]], liked);
  expect(r.liked).toBe(1);
  expect(r.uris.length).toBe(21);
  expect(r.uris).toContain("spotify:track:boa");
});

test("até 100 músicas, sem repetir, sem indisponíveis nem podcasts", () => {
  const items = [...range(150).map((n) => track(n, `A${n % 9}`)), track(1, "A1"), track("x", "A1", { playable: false }), track("p", "A1", { kind: "episode" })];
  const liked = range(60).map((n) => songOf(track(`c${n}`, `A${n % 9}`)));
  const r = smartOrder(items, [], liked);
  expect([r.uris.length, new Set(r.uris).size, r.liked]).toEqual([100, 100, 20]);
  expect(r.uris).not.toContain("spotify:track:x");
  expect(r.uris).not.toContain("spotify:track:p");
});

const TOTAL = 2000;
const state = (more = {}) => ({
  device_id: "d", ready: true, active: true, paused: false, position: 0, duration: 1000, shuffle: true, repeat: 0 as const, ts: Date.now(), track: null, ...more,
});
let failing = false;
beforeEach(() => {
  forget();
  failing = false;
  toast.value = null;
  player.state = state();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { offset: number; uris: string[] }) => {
    if (cmd === "lib_playlist_items") {
      if (failing && a.offset) throw "limite do Spotify";
      return { items: range(100).map((i) => track(a.offset + i, `A${i % 9}`)), total: TOTAL, next: a.offset + 100 };
    }
    if (cmd === "lib_recent") throw "sem permissão";
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "lib_liked") return { items: [], total: 0, next: null };
  });
});
const open = async () => {
  const w = mount(CollectionPage, { props: { route: { name: "playlist", item: { ...track("pl"), kind: "playlist", id: "pl" } } } });
  await flushPromises();
  return w;
};
const press = async (w: Awaited<ReturnType<typeof open>>) => {
  await w.findAll("button").find((b) => b.text() === "Aleatório inteligente")!.trigger("click");
  await flushPromises();
};

test("lista enorme: lê no máximo 5 páginas e desliga o aleatório do Spotify antes de tocar", async () => {
  const w = await open();
  invoke.mockClear();
  await press(w);
  expect(sent("lib_playlist_items").length).toBeLessThanOrEqual(5);
  expect(sent("lib_playlist_items").every((a) => a.offset % 100 === 0 && a.offset < TOTAL)).toBe(true);
  const order = invoke.mock.calls.map((c) => c[0]).filter((c) => c === "set_shuffle" || c === "play_tracks");
  expect(order).toEqual(["set_shuffle", "play_tracks"]);
  expect(sent("play_tracks")[0].uris.length).toBe(100);
  expect(toast.value).toEqual({ text: "Aleatório inteligente: 100 músicas", error: false });
  w.unmount();
});

test("sem cota para ler a lista, avisa e não toca nada", async () => {
  const w = await open();
  forget();
  failing = true;
  // Sorteia sempre páginas que falham.
  const random = vi.spyOn(Math, "random").mockReturnValue(0);
  await press(w);
  random.mockRestore();
  expect(sent("play_tracks")).toEqual([]);
  expect(toast.value).toEqual({ text: "limite do Spotify", error: true });
  expect(w.text()).toContain("Aleatório inteligente");
  w.unmount();
});
