// Tema adaptativo: tira as cores da capa e recolore o tema escolhido. Só a cor muda: cada superfície mantém a
// luminosidade que tinha, então o contraste do texto continua o mesmo. As diretrizes do Spotify permitem usar as
// cores da capa no fundo (conferido em 23/12/2026); a imagem em si nunca é alterada.
import { effectScope, ref, watch } from "vue";
import { player } from "./player";
import { theme } from "./theme";

type Rgb = [number, number, number];
export interface Cover {
  hue: number;
  sat: number;
  /** Segunda cor da capa, para o visualizador. */
  hue2: number;
}

export const adaptive = ref(localStorage.getItem("adaptive") === "on");
/** Muda a cada recoloração: o visualizador relê as cores. */
export const paletteVersion = ref(0);

export function parse(hex: string): Rgb {
  const h = hex.trim().replace("#", "");
  const full = h.length === 3 ? [...h].map((c) => c + c).join("") : h;
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16)) as Rgb;
}
const toHex = (c: Rgb) => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");

function hsl(h: number, s: number, l: number): Rgb {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return 255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
  };
  return [f(0), f(8), f(4)];
}
export function luminance(c: Rgb) {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
export function contrast(a: Rgb, b: Rgb) {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** Cor principal da capa a partir dos pixels RGBA. Capa em preto e branco: sat = 0. */
export function coverOf(px: ArrayLike<number>): Cover {
  const bins = Array.from({ length: 24 }, () => ({ w: 0, x: 0, y: 0, s: 0 }));
  let n = 0;
  for (let i = 0; i + 3 < px.length; i += 4) {
    const [r, g, b] = [px[i] / 255, px[i + 1] / 255, px[i + 2] / 255];
    const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
    const d = max - min;
    n++;
    if (d < 0.04) continue;
    const hue = 60 * (max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4);
    const bin = bins[Math.floor(hue / 15) % 24];
    // Peso = croma: cor viva conta mais que tom escuro ou lavado.
    bin.w += d;
    bin.x += Math.cos((hue * Math.PI) / 180) * d;
    bin.y += Math.sin((hue * Math.PI) / 180) * d;
    bin.s += (d / (1 - Math.abs(max + min - 1) || 1)) * d;
  }
  const hueIn = (b: (typeof bins)[0]) => ((Math.atan2(b.y, b.x) * 180) / Math.PI + 360) % 360;
  const sorted = bins.filter((b) => b.w > 0).sort((a, b) => b.w - a.w);
  if (!n || bins.reduce((t, b) => t + b.w, 0) / n < 0.03) return { hue: 0, sat: 0, hue2: 0 };
  const [best] = sorted;
  const hue = hueIn(best);
  const away = (b: (typeof bins)[0]) => Math.abs(((hueIn(b) - hue + 540) % 360) - 180);
  const second = sorted.find((b) => away(b) > 40 && b.w > best.w * 0.12);
  return { hue, sat: Math.min(1, best.s / best.w), hue2: second ? hueIn(second) : (hue + 35) % 360 };
}

/** A mesma luminosidade de `base` com a cor da capa. */
export function tint(base: string, hue: number, sat: number): string {
  const target = luminance(parse(base));
  let [lo, hi] = [0, 1];
  for (let i = 0; i < 20; i++) {
    const mid = (lo + hi) / 2;
    luminance(hsl(hue, sat, mid)) < target ? (lo = mid) : (hi = mid);
  }
  return toHex(hsl(hue, sat, (lo + hi) / 2));
}

/** Tokens recoloridos. `surfaces`: --surface-1 a 5 do tema escolhido. */
export function palette(c: Cover, surfaces: string[]): Record<string, string> {
  const out: Record<string, string> = {};
  const tinted = surfaces.map((s) => tint(s, c.hue, Math.min(c.sat * 0.6, 0.38)));
  tinted.forEach((v, i) => (out[`--surface-${i + 1}`] = v));
  const dark = luminance(parse(surfaces[1])) < 0.2;
  const sat = c.sat ? Math.max(0.55, Math.min(c.sat, 0.9)) : 0;
  // Clareia (ou escurece, no tema claro) até o destaque ficar legível no painel, no cartão e sobre ele mesmo a 25%.
  let accent = hsl(c.hue, sat, 0.5);
  for (let i = 0; i <= 50; i++) {
    accent = hsl(c.hue, sat, dark ? 0.5 + i * 0.01 : 0.5 - i * 0.01);
    const [panel, card] = [parse(tinted[1]), parse(tinted[2])];
    const soft = panel.map((v, k) => v * 0.75 + accent[k] * 0.25) as Rgb;
    if ([panel, card, soft].every((bg) => contrast(accent, bg) >= 4.5)) break;
  }
  const hex = toHex(accent);
  out["--color-brand"] = hex;
  out["--color-brand-highlight"] = `rgba(${parse(hex).join(", ")}, 0.25)`;
  out["--color-accent-contrast"] = contrast(accent, [0, 0, 0]) >= contrast(accent, [255, 255, 255]) ? "#000000" : "#ffffff";
  // O visualizador é escuro em qualquer tema.
  out["--cover-bg"] = toHex(hsl(c.hue, c.sat * 0.6, 0.03));
  out["--cover-a"] = toHex(hsl(c.hue, sat, 0.56));
  out["--cover-b"] = toHex(hsl(c.hue2, sat, 0.72));
  return out;
}

const hueOf = ([r, g, b]: Rgb) => {
  const [max, d] = [Math.max(r, g, b), Math.max(r, g, b) - Math.min(r, g, b)];
  if (!d) return 0;
  return 60 * (max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4);
};

/** Cores do visualizador a partir do tema em uso. `get` lê um token. O fundo é o do tema, mais escuro: a luz das cenas se soma a ele. */
export function sceneColors(get: (token: string) => string) {
  const a = toHex(parse(get("--cover-a") || get("--color-brand")));
  const bg = luminance(parse(get("--surface-1"))) < 0.2 ? get("--surface-1") : get("--cover-bg") || get("--color-text-primary");
  // Segunda cor: a da capa ou uma vizinha do destaque, mais clara.
  return { a, bg: toHex(parse(bg).map((v) => v * 0.45) as Rgb), b: get("--cover-b") || toHex(hsl((hueOf(parse(a)) + 40) % 360, 0.85, 0.62)) };
}

const NAMES = [1, 2, 3, 4, 5].map((n) => `--surface-${n}`);
const applied = new Set<string>();

function paint(cover: Cover | null) {
  const root = document.documentElement;
  applied.forEach((n) => root.style.removeProperty(n));
  applied.clear();
  if (cover) {
    const css = getComputedStyle(root);
    const surfaces = NAMES.map((n) => css.getPropertyValue(n).trim());
    if (surfaces.every((s) => /^#[0-9a-f]{3,8}$/i.test(s))) {
      for (const [name, value] of Object.entries(palette(cover, surfaces))) {
        root.style.setProperty(name, value);
        applied.add(name);
      }
    }
  }
  paletteVersion.value++;
}

async function read(url: string): Promise<Cover> {
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = url;
  await img.decode();
  const c = document.createElement("canvas");
  c.width = c.height = 48;
  const ctx = c.getContext("2d", { willReadFrequently: true })!;
  ctx.drawImage(img, 0, 0, 48, 48);
  return coverOf(ctx.getImageData(0, 0, 48, 48).data);
}

/** Acompanha a faixa, o tema e a opção. Devolve como parar. */
export function startAdaptive(readCover = read) {
  const scope = effectScope(true);
  scope.run(() => {
    // Sem capa por um instante (troca de faixa) ou capa que não abriu: ficam as cores da anterior.
    const cover = ref<Cover | null>(null);
    watch(
      () => (adaptive.value ? player.state?.track?.image : null),
      async (url) => {
        if (!url) return;
        const c = await readCover(url).catch(() => null);
        if (c && player.state?.track?.image === url) cover.value = c;
      },
      { immediate: true },
    );
    watch([adaptive, theme, cover], () => paint(adaptive.value ? cover.value : null), { immediate: true });
    watch(adaptive, (on) => localStorage.setItem("adaptive", on ? "on" : "off"));
  });
  return () => {
    scope.stop();
    paint(null);
  };
}
