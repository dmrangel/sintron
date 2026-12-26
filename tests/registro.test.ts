// 26/12/2026: no modo sem Premium o app travava depois de 2 horas: a capa ia para a tela a cada atualização.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import { reactive } from "vue";

const invoke = vi.hoisted(() => vi.fn());
const heard = vi.hoisted(() => new Map<string, (e: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async (name: string, f: never) => (heard.set(name, f), () => {})) }));

import SpatialEffects from "../src/components/SpatialEffects.vue";
import { RACE_PRESETS } from "../src/dsp";
import { notify } from "../src/library";
import { player, startListening } from "../src/player";
import { onVueError, startReport } from "../src/report";
import { presetPlano } from "./preset";

const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
beforeEach(() => {
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { id: number }) => (cmd === "app_cover" ? `capa ${a.id}` : null));
});

test("a capa é pedida uma vez por música e fica nas atualizações seguintes", async () => {
  startListening();
  const state = (cover: number | null, ts: number) =>
    heard.get("player-state")!({ payload: { external: true, ts, track: { uri: `app:${cover}`, name: "x", artists: "y", album: null, image: null, cover } } });
  state(null, 1);
  expect(player.state!.track!.image).toBe(null);
  state(7, 2);
  await flushPromises();
  expect(player.state!.track!.image).toBe("capa 7");
  for (let i = 3; i < 50; i++) state(7, i);
  expect(player.state!.track!.image).toBe("capa 7");
  expect(sent("app_cover")).toEqual([{ id: 7 }]);
  // Trocou de música antes de a capa chegar: a antiga não aparece na nova.
  state(8, 60);
  state(9, 61);
  await flushPromises();
  expect(player.state!.track!.image).toBe("capa 9");
});

test("erros da tela e avisos vão para o registro, sem passar de 30 por minuto", async () => {
  vi.useFakeTimers();
  vi.spyOn(console, "error").mockImplementation(() => {});
  startReport();
  notify("Fila atualizada");
  expect(sent("log_ui")).toEqual([]);
  notify("sem cota", true);
  onVueError(new Error("quebrou"), null, "render");
  expect(sent("log_ui")[0].text).toBe("aviso: sem cota");
  expect(sent("log_ui")[1].text).toContain("quebrou");
  for (let i = 0; i < 100; i++) notify(`erro ${i}`, true);
  expect(sent("log_ui").length).toBe(30);
  await vi.advanceTimersByTimeAsync(60_000);
  notify("outro", true);
  expect(sent("log_ui").length).toBe(31);
  expect(sent("ui_alive").length).toBeGreaterThan(10);
  vi.useRealTimers();
});

// 26/12/2026: "nem parece que funciona": 70 µs não serve para caixas comuns.
test("R.A.C.E.: ligar troca o ajuste antigo por um que age, sem mexer no que o usuário escolheu", async () => {
  const preset = reactive(presetPlano());
  Object.assign(preset.ambiophonics, { enabled: false, delay_us: 70, attenuation_db: 3, low_hz: 250, high_hz: 5000 });
  const w = mount(SpatialEffects, { props: { preset } });
  const click = (t: string) => w.findAll("button").find((b) => b.text().startsWith(t))!.trigger("click");
  await click("Ambiophonic");
  expect(preset.ambiophonics).toMatchObject({ enabled: true, delay_us: RACE_PRESETS[1].delay_us });
  await click("Caixas grandes");
  expect(preset.ambiophonics.delay_us).toBe(220);
  preset.ambiophonics.delay_us = 180;
  await click("Nenhum");
  await click("Ambiophonic");
  expect(preset.ambiophonics.delay_us).toBe(180);
  expect(w.emitted("apply")!.length).toBe(4);
  w.unmount();
});
