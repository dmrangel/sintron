import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const { invoke, listeners } = vi.hoisted(() => ({ invoke: vi.fn(), listeners: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async (n: string, f: (e: { payload: unknown }) => void) => ((listeners[n] = f), () => delete listeners[n]) }));

import { adaptive, contrast, coverOf, luminance, palette, parse, startAdaptive, tint } from "../src/adaptive";
import App from "../src/App.vue";
import { nav } from "../src/library";
import { player } from "../src/player";
import { setTheme } from "../src/theme";
import { Scene, shown, style, STYLES, type Frame } from "../src/visualizer";
import { presetPlano } from "./preset";

let w: VueWrapper | null = null;
const fps = () => invoke.mock.calls.filter((c) => c[0] === "visualizer").map((c) => c[1].fps);
const DARK = ["#16181c", "#1d1f23", "#27292e", "#34363c", "#42444a"];
const LIGHT = ["#ebebeb", "#f5f5f5", "#f8f8f8", "#ffffff", "#dddddd"];
const pixels = (...colors: [number, number, number][]) => colors.flatMap((c) => Array.from({ length: 50 }, () => [...c, 255]).flat());

async function open() {
  w = mount(App, { attachTo: document.body });
  await flushPromises();
  return w;
}
beforeEach(() => {
  shown.value = true;
  adaptive.value = false;
  player.state = null;
  nav.stack = [{ name: "eq" }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => {
    if (cmd === "app_status") return { client_id: null, logged_in: false, device_ready: false, needs_relogin: false, redirect_uri: "", app_mode: true };
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "dsp_status") return { running: true };
    if (cmd === "preset_list") return [];
  });
});
afterEach(() => {
  w?.unmount();
  w = null;
});

test("a seta expande e o Esc diminui; o som só é escutado com o visualizador na tela", async () => {
  const app = await open();
  expect(fps()).toEqual([30]);
  await app.get("[aria-label='Expandir o visualizador']").trigger("click");
  expect(app.get("[aria-label=Visualizador]").classes()).toContain("fixed");
  expect(fps().at(-1)).toBe(60);
  await app.findAll("button").find((b) => b.text() === "Megacidade")!.trigger("click");
  expect(style.value).toBe("cidade");
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await flushPromises();
  expect(app.get("[aria-label=Visualizador]").classes()).not.toContain("fixed");
  shown.value = false;
  await flushPromises();
  expect(app.find("[aria-label=Visualizador]").exists()).toBe(false);
  expect(fps().at(-1)).toBe(0);
  expect(listeners.spectrum).toBeUndefined();
});

test("ir para outra tela fecha o visualizador expandido", async () => {
  const app = await open();
  await app.get("[aria-label='Expandir o visualizador']").trigger("click");
  nav.stack = [{ name: "settings" }];
  await flushPromises();
  expect(app.get("[aria-label=Visualizador]").classes()).not.toContain("fixed");
});

test("todas as cenas desenham no silêncio, na música e em tamanho mínimo, sem número inválido", () => {
  const bad: string[] = [];
  let calls = 0;
  for (const { id } of STYLES) {
    for (const [width, height] of [[184, 100], [1280, 700], [3, 2]]) {
      const ctx: unknown = new Proxy({ canvas: { width, height } } as Record<string, unknown>, {
        get: (t, k) => {
          if (k in t) return t[k as string];
          return (...a: unknown[]) => {
            calls++;
            if (a.some((v) => typeof v === "number" && !Number.isFinite(v))) bad.push(`${id} ${String(k)} ${a}`);
            if (k === "arc" && (a[2] as number) < 0) bad.push(`${id} raio negativo`);
            return { addColorStop() {} };
          };
        },
      });
      const s = new Scene();
      for (let n = 0; n < 60; n++) {
        const level = n < 10 ? 0 : n % 15 < 4 ? 255 : 60;
        const f: Frame = { bands: Array(48).fill(level), wave: Array.from({ length: 128 }, (_, i) => Math.round(Math.sin(i) * level * 0.49)) };
        s.feed(f, n === 0 ? 1e6 : 1 / 30);
        s.draw(ctx as CanvasRenderingContext2D, id, { bg: "#000", a: "#f00", b: "#fff" });
      }
    }
  }
  expect(bad).toEqual([]);
  expect(calls).toBeGreaterThan(1000);
});

test("a cor vem da parte viva da capa; preto e branco não vira cor", () => {
  const c = coverOf(pixels([20, 20, 22], [20, 20, 22], [200, 30, 40], [30, 60, 160]));
  expect(Math.min(c.hue, 360 - c.hue)).toBeLessThan(12);
  expect(Math.abs(c.hue2 - 226)).toBeLessThan(12);
  expect(coverOf(pixels([0, 0, 0], [128, 128, 128], [255, 255, 255])).sat).toBe(0);
  expect(coverOf([]).sat).toBe(0);
});

test("o tema adaptativo nunca piora a leitura, com qualquer cor", () => {
  for (const [surfaces, text] of [[DARK, "#96a2b0"], [LIGHT, "#484d54"]] as const) {
    for (let hue = 0; hue < 360; hue += 15) {
      for (const sat of [0, 0.3, 1]) {
        const p = palette({ hue, sat, hue2: hue }, [...surfaces]);
        surfaces.forEach((s, i) => {
          const now = contrast(parse(text), parse(p[`--surface-${i + 1}`]));
          expect(now).toBeGreaterThan(contrast(parse(text), parse(s)) * 0.96);
        });
        const accent = parse(p["--color-brand"]);
        expect(contrast(accent, parse(p["--surface-2"]))).toBeGreaterThanOrEqual(4.4);
        expect(contrast(accent, parse(p["--color-accent-contrast"]))).toBeGreaterThanOrEqual(4.5);
      }
    }
  }
  expect(Math.abs(luminance(parse(tint("#27292e", 10, 0.4))) - luminance(parse("#27292e")))).toBeLessThan(0.002);
});

test("liga, acompanha a música, sobrevive à troca de tema e desliga sem deixar cor", async () => {
  const root = document.documentElement;
  const css = document.createElement("style");
  css.textContent = `:root { ${DARK.map((c, i) => `--surface-${i + 1}: ${c}`).join(";")} }`;
  document.head.append(css);
  const brand = () => root.style.getPropertyValue("--color-brand");
  const track = (image: string | null) => (player.state = { track: { uri: "u", name: "n", artists: "a", album: null, image } } as typeof player.state);
  const stop = startAdaptive(async (url) => {
    if (url === "quebrada") throw new Error();
    return { hue: url === "azul" ? 220 : 0, sat: 0.8, hue2: 90 };
  });
  track("vermelha");
  await flushPromises();
  expect(brand()).toBe("");
  adaptive.value = true;
  await flushPromises();
  const red = brand();
  expect(red).not.toBe("");
  // Sem capa por um instante, ou capa que não abre: não pisca para o tema original.
  for (const image of [null, "quebrada"]) {
    track(image);
    await flushPromises();
    expect(brand()).toBe(red);
  }
  track("azul");
  await flushPromises();
  expect(brand()).not.toBe(red);
  setTheme("modrinth-oled");
  await flushPromises();
  expect(brand()).not.toBe("");
  adaptive.value = false;
  await flushPromises();
  expect(brand()).toBe("");
  expect(root.style.getPropertyValue("--surface-1")).toBe("");
  stop();
  css.remove();
});
