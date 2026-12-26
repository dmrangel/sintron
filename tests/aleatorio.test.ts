// Aleatório inteligente (26/12/2026).
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { forget, songOf, toast, type Item } from "../src/library";
import PlayerBar from "../src/components/PlayerBar.vue";
import CollectionPage from "../src/pages/CollectionPage.vue";
import { player } from "../src/player";
import { DJ_URI } from "../src/player";
import { LIKED_ORIGIN, setSource } from "../src/queue";
import { smartOn, smartOrder, spread } from "../src/smart";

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
    if (cmd === "lib_liked") return { items: range(30).map((n) => track(n, `A${n % 5}`)), total: 30, next: null };
    if (cmd === "lib_queue") return { current: track(1), next: [2, 3, 4, 5].map((n) => track(n)) };
    if (cmd === "dsp_get") return { volume: 50, enabled: true, preset: null };
    if (cmd === "dsp_status") return { running: true };
  });
});
const open = async () => {
  const w = mount(CollectionPage, { props: { route: { name: "playlist", item: { ...track("pl"), kind: "playlist", uri: "spotify:playlist:pl" } } } });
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
  // Se a página sorteada não tiver as curtidas, algumas entram na mistura.
  expect(toast.value?.text).toMatch(/^Aleatório inteligente: 100 músicas(, \d+ das suas curtidas)?$/);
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

// 26/12/2026: o usuário quis ligar a qualquer momento, sem abrir a lista.
const PLAYLIST = "spotify:playlist:pl";
const playing = (n: number, more = {}) => {
  player.state = state({ track: { uri: `spotify:track:${n}`, name: `Faixa ${n}`, artists: `A${n % 9}`, album: null, image: null }, position: 500, paused: true, ...more });
};
const bar = async () => {
  setSource([]);
  const w = mount(PlayerBar);
  await flushPromises();
  invoke.mockClear();
  const click = async () => {
    await w.get("[aria-label^=Aleatório]").trigger("click");
    await flushPromises();
  };
  return { w, click };
};

test("barra: desligado, aleatório, inteligente e desligado, sem trocar a música nem despausar", async () => {
  const { w, click } = await bar();
  playing(1, { context: PLAYLIST, shuffle: false });
  await click();
  expect(sent("set_shuffle")).toEqual([{ on: true }]);
  playing(1, { context: PLAYLIST });
  await click();
  const [{ uris, positionMs }] = sent("play_tracks");
  expect([uris[0], uris.length, new Set(uris).size, positionMs]).toEqual(["spotify:track:1", 100, 100, 500]);
  expect(sent("pause").length).toBe(1);
  // A lista mandada pelo Sintron não tem endereço.
  playing(1, { shuffle: false, context: null });
  await flushPromises();
  expect(w.find("[aria-label='Aleatório inteligente ligado']").exists()).toBe(true);
  // Uma das curtidas misturadas não está na playlist: não há de onde seguir.
  playing(99999, { shuffle: false, context: null });
  await click();
  expect(String(w.emitted("error")![0])).toContain("veio das suas curtidas");
  expect(smartOn.value).toBe(true);
  // As curtidas do teste vão de 0 a 29.
  const other = uris.map((u: string) => Number(u.split(":")[2])).find((n: number) => n >= 30);
  playing(other, { shuffle: false, context: null });
  await click();
  expect(sent("play_context")).toEqual([{ context: PLAYLIST, start: `spotify:track:${other}`, positionMs: 500 }]);
  expect(smartOn.value).toBe(false);
  w.unmount();
});

test("curtidas: desligar volta à ordem da lista a partir da música atual", async () => {
  const { w, click } = await bar();
  const items = range(30).map((n) => track(n, `A${n % 5}`));
  setSource(items.map((t) => t.uri), items, LIKED_ORIGIN);
  const now = { track: { uri: "spotify:track:27", name: "Faixa 27", artists: "A2", album: null, image: null }, context: null };
  playing(27, now);
  await click();
  expect(sent("play_tracks")[0].uris.length).toBe(30);
  playing(27, { ...now, shuffle: false });
  await click();
  expect(sent("play_tracks")[1].uris).toEqual([27, 28, 29].map((n) => `spotify:track:${n}`));
  w.unmount();
});

test("playlist que o Spotify não deixa ler: mistura a fila; o DJ não tem o botão", async () => {
  const { w, click } = await bar();
  const usual = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, a: never) => {
    if (cmd === "lib_playlist_items") throw "404";
    return usual(cmd, a);
  });
  playing(1, { context: "spotify:playlist:37i9editorial" });
  await click();
  expect([...sent("play_tracks")[0].uris].sort()).toEqual([1, 2, 3, 4, 5].map((n) => `spotify:track:${n}`));
  player.state = state({ context: PLAYLIST });
  expect(smartOn.value).toBe(false);
  player.state = state({ context: DJ_URI });
  await flushPromises();
  expect(w.get("[aria-label^=Aleatório]").classes()).toContain("invisible");
  w.unmount();
});
