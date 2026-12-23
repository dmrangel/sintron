import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import { reactive } from "vue";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import LoadMore from "../src/components/LoadMore.vue";
import { forget, nav, unique, type Item } from "../src/library";
import ArtistPage from "../src/pages/ArtistPage.vue";
import ArtistSongsPage from "../src/pages/ArtistSongsPage.vue";

const bk = { id: "bk", name: "BK" };
const track = (id: string, name: string, artist = bk, ms = 100_000): Item => ({
  kind: "track", id, uri: `spotify:track:${id}`, name, subtitle: artist.name, image: null, duration_ms: ms, artists: [artist], album: null, playable: true,
});
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const rows = (w: { findAll: (s: string) => { text: () => string }[] }) => w.findAll("li .truncate.font-medium").map((e) => e.text());
let near: (e: { isIntersecting: boolean }[]) => void;

beforeEach(() => {
  vi.useFakeTimers();
  forget();
  vi.stubGlobal("IntersectionObserver", class {
    constructor(cb: typeof near) { near = cb; }
    observe() {}
    disconnect() {}
  });
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { offset: number; uris: string[] }) => {
    if (cmd === "lib_artist") return { ...track("bk", "BK"), kind: "artist" };
    if (cmd === "lib_search")
      return { tracks: { items: [track("1", "Amanhecer"), track("x", "Homônimo", { id: "outro", name: "BK" }), ...[2, 3, 4, 5, 6].map((n) => track(`${n}`, `Faixa ${n}`))], total: 7, next: null } };
    if (cmd === "lib_artist_songs")
      return [
        { items: [track("1", "Amanhecer"), track("2", "Só Quero Ver")], total: 30, next: 10 },
        { items: [track("1b", "Amanhecer", bk, 101_000)], total: 30, next: 20 },
        { items: [track("3", "Julius")], total: 30, next: null },
      ][a.offset / 10];
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    return { items: [], total: 0, next: null };
  });
});

test("artista mostra 5 principais, sem homônimos, e abre a lista completa", async () => {
  const w = mount(ArtistPage, { props: { id: "bk" } });
  await flushPromises();
  expect(sent("lib_search")).toEqual([{ q: 'artist:"BK"', kinds: "track", offset: 0 }]);
  expect(rows(w)).toEqual(["Amanhecer", "Faixa 2", "Faixa 3", "Faixa 4", "Faixa 5"]);
  await w.findAll("button").find((b) => b.text() === "Mostrar todas")!.trigger("click");
  expect(nav.stack[nav.stack.length - 1]).toEqual({ name: "artist-songs", id: "bk", artist: "BK" });
});

test("todas as músicas: junta os lançamentos sem repetir e toca a partir da escolhida", async () => {
  const w = mount(ArtistSongsPage, { props: { id: "bk", artist: "BK" } });
  await flushPromises();
  near([{ isIntersecting: true }]);
  await vi.advanceTimersByTimeAsync(2000);
  expect(sent("lib_artist_songs").map((a) => a.offset)).toEqual([0, 10, 20]);
  expect(rows(w)).toEqual(["Amanhecer", "Só Quero Ver", "Julius"]);
  expect(w.text()).toContain("3 músicas");
  await w.get("[aria-label='Tocar Só Quero Ver']").trigger("click");
  expect(sent("play_tracks")[0].uris).toEqual(["spotify:track:2", "spotify:track:3"]);
});

test("mesmo título com duração diferente (ao vivo, remix) não some", () => {
  expect(unique([track("1", "Julius"), track("2", "Julius", bk, 140_000)]).length).toBe(2);
});

test("página sem nada novo não para o carregamento, mesmo vinda do cache", async () => {
  const state = reactive({ items: [], next: 10 as number | null, loading: false, error: "" });
  const w = mount(LoadMore, { props: { state } });
  near([{ isIntersecting: true }]);
  // Do cache: loading liga e desliga antes de a tela notar.
  state.loading = true;
  state.next = 20;
  state.loading = false;
  await flushPromises();
  expect(w.emitted("more")!.length).toBe(2);
});
