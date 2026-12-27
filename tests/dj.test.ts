// DJ do Spotify (26/12/2026): toca pelo Sintron, mas os pedidos só existem no aplicativo oficial.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import html from "../src-tauri/player/player.html?raw";
import PlayerBar from "../src/components/PlayerBar.vue";
import { toast, type Item } from "../src/library";
import HomePage from "../src/pages/HomePage.vue";
import QueuePage from "../src/pages/QueuePage.vue";
import { DJ_URI, player } from "../src/player";
import { applyOrder } from "../src/queue";

const track = (n: number): Item => ({
  kind: "track", id: `${n}`, uri: `spotify:track:${n}`, name: `Faixa ${n}`, subtitle: "Ana", image: null, duration_ms: 1000, artists: [], album: null, playable: true,
} as Item);
const playing = (context: string | null) => {
  player.state = {
    device_id: "d", ready: true, active: true, paused: false, position: 0, duration: 1000, shuffle: false, repeat: 0, ts: Date.now(), context,
    track: { uri: "spotify:track:1", name: "Faixa 1", artists: "Ana", album: null, image: null },
  };
};
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

beforeEach(() => {
  toast.value = null;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { uris: string[] }) => {
    if (cmd === "lib_queue") return { current: track(1), next: [track(2), track(3)] };
    if (cmd === "lib_are_liked") return a.uris.map(() => false);
    if (cmd === "dsp_get") return { volume: 50, enabled: true, preset: null };
    if (cmd === "dsp_status") return { running: true };
    if (cmd.startsWith("lib_")) return { items: [], total: 0, next: null };
  });
});

test("o botão da tela inicial toca o DJ", async () => {
  const w = mount(HomePage);
  await flushPromises();
  await w.findAll("button").find((b) => b.text() === "DJ do Spotify")!.trigger("click");
  await flushPromises();
  expect(sent("play_uri")).toEqual([{ input: DJ_URI }]);
  w.unmount();
});

test("pedir ao DJ só aparece com ele tocando e não mexe na reprodução", async () => {
  playing("spotify:playlist:outra");
  const w = mount(PlayerBar);
  await flushPromises();
  expect(w.find("[aria-label='Pedir ao DJ']").exists()).toBe(false);
  playing(DJ_URI);
  await flushPromises();
  expect(w.find("[aria-label='Repetir']").exists()).toBe(false);
  invoke.mockClear();
  await w.get("[aria-label='Pedir ao DJ']").trigger("click");
  await flushPromises();
  expect(invoke.mock.calls.map((c) => c[0]).filter((c) => !c.startsWith("dsp_"))).toEqual(["open_spotify_app"]);
  expect(toast.value?.text).toContain("botão do DJ");
  w.unmount();
});

test("a fila do DJ não pode ser movida: a lista nova encerraria o DJ", async () => {
  playing("spotify:playlist:outra");
  const w = mount(QueuePage);
  await flushPromises();
  expect(w.find("[aria-label='Mover Faixa 2']").exists()).toBe(true);
  playing(DJ_URI);
  await flushPromises();
  expect(w.find("[aria-label='Mover Faixa 2']").exists()).toBe(false);
  // Um movimento que ainda ia ser enviado quando o DJ começou.
  await expect(applyOrder([track(3), track(2)])).rejects.toContain("DJ");
  expect(sent("play_tracks")).toEqual([]);
  w.unmount();
});

test("a página do player informa de qual lista vem a música", () => {
  const post = html.slice(html.indexOf("function post(extra)"), html.indexOf("// O volume é o do CamillaDSP"));
  const fetched = vi.fn((_url: string, _init: { body: string }) => Promise.resolve());
  new Function("lastState", "deviceId", "fetch", `${post}; post();`)({ paused: false, context: { uri: DJ_URI } }, "d", fetched);
  expect(JSON.parse(fetched.mock.calls[0][1].body).context).toBe(DJ_URI);
});

/** Roda a página do player inteira, com um Spotify de mentira. */
function runPlayer() {
  const on: Record<string, (x: unknown) => void> = {};
  const states: Record<string, unknown>[] = [];
  const sdk = { connect: vi.fn(async () => true), disconnect: vi.fn(), setVolume: vi.fn(async () => {}), getCurrentState: vi.fn(async (): Promise<unknown> => null), addListener: (n: string, f: (x: unknown) => void) => (on[n] = f) };
  const win: Record<string, () => void> = {};
  const fetched = async (url: string, init?: { body: string }) => {
    if (url === "/state") states.push(JSON.parse(init!.body));
    return url.startsWith("/volume") ? new Promise(() => {}) : { ok: true, text: async () => "1.0-1" };
  };
  const audio = class { destination = {}; createConstantSource = () => ({ connect: (g: unknown) => g, start() {} }); createGain = () => ({ gain: {}, connect() {} }); close = async () => {}; };
  const script = html.split("<script>")[1].split("</script>")[0];
  new Function("window", "Spotify", "fetch", "AudioContext", "document", script)(win, { Player: class { constructor() { return sdk; } } }, fetched, audio, { getElementById: () => ({}) });
  win.onSpotifyWebPlaybackSDKReady();
  return { on, states, sdk, last: () => states[states.length - 1] };
}

// 27/12/2026: depois de suspender o computador havia uma tentativa só, e a tela seguia "tocando".
test("player sem conexão deixa de parecer tocando e insiste até voltar", async () => {
  vi.useFakeTimers();
  const { on, sdk, last } = runPlayer();
  await vi.advanceTimersByTimeAsync(10);
  on.ready({ device_id: "d" });
  on.player_state_changed({ paused: false, position: 0, duration: 1000, repeat_mode: 0 });
  expect(last()).toMatchObject({ ready: true, active: true, paused: false });
  sdk.connect.mockResolvedValue(false);
  on.not_ready({ device_id: "d" });
  expect(last()).toMatchObject({ ready: false, active: false, paused: true });
  await vi.advanceTimersByTimeAsync(120_000);
  expect(sdk.connect.mock.calls.length).toBeGreaterThan(4);
  on.ready({ device_id: "novo" });
  const tries = sdk.connect.mock.calls.length;
  await vi.advanceTimersByTimeAsync(300_000);
  expect(sdk.connect.mock.calls.length).toBe(tries);
  vi.useRealTimers();
});

test("reprodução levada para outro aparelho aparece como parada; conta sem Premium não insiste", async () => {
  vi.useFakeTimers();
  const { on, sdk, last } = runPlayer();
  on.ready({ device_id: "d" });
  on.player_state_changed({ paused: false, position: 0, duration: 1000, repeat_mode: 0 });
  await vi.advanceTimersByTimeAsync(1100);
  expect(last()).toMatchObject({ ready: true, active: false });
  on.account_error({ message: "premium" });
  on.not_ready({ device_id: "d" });
  const tries = sdk.connect.mock.calls.length;
  await vi.advanceTimersByTimeAsync(60_000);
  expect(sdk.connect.mock.calls.length).toBe(tries);
  vi.useRealTimers();
});
