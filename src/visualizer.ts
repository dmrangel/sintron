// Cenas do visualizador, desenhadas na placa de vídeo (light.ts) com os dados de src-tauri/src/vis.rs. Desenhos próprios.
// As cores são as do tema do app (adaptive.ts, sceneColors); com o tema adaptativo, as da capa.
import { invoke } from "@tauri-apps/api/core";
import { ref, watch } from "vue";
import type { Pen, Rgb } from "./light";

export interface Frame {
  /** 48 faixas, dos graves aos agudos, 0 a 255. */
  bands: number[];
  /** 128 pontos da onda, -127 a 127. */
  wave: number[];
}

export const STYLES = [
  { id: "reator", label: "Reator" },
  { id: "abismo", label: "Buraco negro" },
  { id: "horizonte", label: "Horizonte" },
  { id: "nucleo", label: "Núcleo" },
] as const;
export type StyleId = (typeof STYLES)[number]["id"];

export const shown = ref(localStorage.getItem("vis") !== "off");
export const style = ref<StyleId>(STYLES.find((s) => s.id === localStorage.getItem("vis-style"))?.id ?? "reator");
/** Aberto no espaço todo. Os botões que levam a outra tela o fecham. */
export const expanded = ref(false);
watch(shown, (on) => localStorage.setItem("vis", on ? "on" : "off"));
watch(style, (id) => localStorage.setItem("vis-style", id));

export const setFps = (fps: number) => invoke<void>("visualizer", { fps });

/** Sempre #rrggbb. */
export interface Colors {
  bg: string;
  a: string;
  b: string;
}

const TAU = Math.PI * 2;
/** Sorteio fixo por posição. */
const hash = (n: number) => {
  const s = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return s - Math.floor(s);
};
const WHITE: Rgb = [1, 1, 1];
/** #rrggbb para 0 a 1. */
export const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as Rgb;
const blend = (a: Rgb, b: Rgb, k: number) => a.map((v, i) => v + (b[i] - v) * k) as Rgb;

interface Speck {
  /** Direção (0 a 1), distância percorrida (0 a 1), velocidade e tamanho. */
  at: number;
  d: number;
  v: number;
  size: number;
}

/** O som suavizado e o que sobra de um quadro para o outro. */
export class Scene {
  readonly bands = new Float32Array(48);
  readonly wave = new Float32Array(128);
  private peaks = new Float32Array(48);
  bass = 0;
  mid = 0;
  high = 0;
  /** 1 na batida, caindo em seguida. */
  beat = 0;
  private slow = 0;
  private loudest = 0.4;
  private t = 0;
  private dt = 1;
  /** Buraco negro: anéis soltos, poeira e quanto o último anel já se afastou. */
  private rings: { shape: Float32Array; scale: number }[] = [];
  private dust: { at: number; d: number; from: number; end: number; v: number; size: number }[] = [];
  private apart = 0;
  private frame: Frame = { bands: [], wave: [] };
  private specks: Speck[] = Array.from({ length: 150 }, (_, i) => ({ at: hash(i), d: hash(i + 500), v: 0.4 + hash(i + 900) * 0.9, size: hash(i + 1300) }));

  feed(f: Frame) {
    this.frame = f;
  }

  /** Avança `seconds` em direção ao último som recebido. */
  step(seconds: number) {
    const s = Math.min(Math.max(seconds, 0.001), 0.1);
    this.dt = s * 30;
    this.t += s;
    const near = (speed: number) => 1 - (1 - speed) ** this.dt;
    // Música baixa e música alta enchem a tela do mesmo jeito.
    const top = Math.max(0, ...this.frame.bands) / 255;
    this.loudest = Math.max(0.35, this.loudest + (top - this.loudest) * (top > this.loudest ? near(0.3) : near(0.006)));
    for (let i = 0; i < 48; i++) {
      const v = Math.min(1, (this.frame.bands[i] ?? 0) / 255 / this.loudest) ** 1.8;
      this.bands[i] += (v - this.bands[i]) * near(v > this.bands[i] ? 0.72 : 0.2);
      this.peaks[i] = Math.max(this.bands[i], this.peaks[i] - 0.012 * this.dt);
    }
    for (let i = 0; i < 128; i++) this.wave[i] += ((this.frame.wave[i] ?? 0) / 127 / this.loudest - this.wave[i]) * near(0.7);
    const mean = (a: number, b: number) => this.bands.subarray(a, b).reduce((x, y) => x + y, 0) / (b - a);
    [this.bass, this.mid, this.high] = [mean(1, 11), mean(11, 30), mean(30, 48)];
    if (this.bass > this.slow * 1.2 + 0.04 && this.beat < 0.35) this.beat = 1;
    this.beat *= 0.85 ** this.dt;
    this.slow += (this.bass - this.slow) * near(0.08);
    for (const p of this.specks) {
      p.d += p.v * s * (0.12 + this.bass * 0.5 + this.beat * 0.7);
      if (p.d > 1) [p.d, p.at, p.v, p.size] = [0, Math.random(), 0.4 + Math.random() * 0.9, Math.random()];
    }
  }

  draw(p: Pen, id: StyleId, a: Rgb, b: Rgb) {
    this[id](p, a, b);
  }

  /** Anel de barras, com o clarão do grave à direita, sobre um painel de circuitos. */
  private reator(p: Pen, a: Rgb, b: Rgb) {
    const { w, h } = p;
    const u = Math.min(w, h);
    const [cx, cy] = [w / 2, h / 2];
    // Começa bem fora da tela, para a borda da luz nunca aparecer no canto.
    p.edge(w * 0.26, -h * 0.85, w * 0.58, h * 0.75, w * 3, a, 0.3 + this.bass * 0.14, a, 0);
    this.circuits(p, a);
    // Estilhaços fugindo do centro.
    const reach = Math.hypot(w, h) / 2;
    for (const s of this.specks) {
      const [x, y, d] = [Math.cos(s.at * TAU), Math.sin(s.at * TAU), u * 0.24 + s.d * reach];
      const long = d + u * (0.02 + s.size * 0.07) * (0.6 + s.d);
      p.line(cx + x * d, cy + y * d, cx + x * long, cy + y * long, (u / 700) * (0.6 + s.size), a, Math.sin(s.d * Math.PI) * (0.12 + s.size * 0.35));
    }
    const n = 96;
    const r = u * (0.205 + this.bass * 0.012 + this.beat * 0.008);
    const bar = ((TAU * r) / n) * 0.66;
    for (let i = 0; i < n; i++) {
      // Grave à direita, agudo à esquerda, igual em cima e embaixo.
      const side = Math.abs(i <= n / 2 ? i : n - i) / (n / 2);
      const v = this.bands[Math.min(47, Math.floor(side * 47))] * (1 - side * 0.25);
      const [x, y] = [Math.cos((i / n) * TAU), Math.sin((i / n) * TAU)];
      const top = r + u * (0.045 + v * 0.17);
      const tip = top + u * (0.05 + v * 0.16);
      p.line(cx + x * top, cy + y * top, cx + x * tip, cy + y * tip, u / 620, a, 0.16 + v * 0.35);
      p.line(cx + x * r, cy + y * r, cx + x * top, cy + y * top, bar, a, 0.45 + v * 0.45, v > 0.6 && side < 0.12 ? b : a, 0.88);
    }
    p.hole(cx, cy, r - bar * 0.7);
    this.circle(p, cx, cy, r * 0.9, u / 640, WHITE, 0.55);
    // Clarão: um núcleo branco no anel e feixes que se afinam.
    const power = Math.min(1, 0.15 + this.bass * 1.1 + this.beat * 0.45);
    const [fx, fy] = [cx + r * 1.06, cy - u * 0.012];
    for (let i = 0; i < 9; i++) {
      const sway = 0.5 + 0.5 * Math.sin(this.t * (1.3 + i * 0.37) + i * 2.1);
      const [turn, long] = [(hash(i + 60) - 0.5) * 0.75 - 0.05, u * (0.2 + sway * 0.75) * power];
      const [dx, dy] = [Math.cos(turn) * long, Math.sin(turn) * long];
      const wide = u * (0.008 + hash(i + 70) * 0.01);
      p.beam(fx, fy, fx + dx, fy + dy, wide, b, 0.6 * power, a, 0);
      p.beam(fx, fy, fx + dx * 0.55, fy + dy * 0.55, wide * 0.7, WHITE, 0.7 * power, b, 0);
    }
    p.glow(fx, fy, u * (0.05 + power * 0.1), u * (0.02 + power * 0.045), b, power * 0.8);
    p.glow(fx, fy, u * (0.012 + power * 0.028), u * (0.012 + power * 0.028), WHITE, power);
  }

  private circle(p: Pen, cx: number, cy: number, r: number, width: number, c: Rgb, alpha: number) {
    const n = 120;
    for (let i = 0; i < n; i++) {
      const [f, g] = [(i / n) * TAU, ((i + 1) / n) * TAU];
      p.edge(cx + Math.cos(f) * r, cy + Math.sin(f) * r, cx + Math.cos(g) * r, cy + Math.sin(g) * r, width, c, alpha);
    }
  }

  /** Trilhas de circuito nos cantos e marcas soltas, piscando de leve. */
  private circuits(p: Pen, a: Rgb) {
    const { w, h } = p;
    const u = Math.min(w, h);
    const px = Math.max(0.6, u / 720);
    // Caminho em frações da tela, no canto superior direito; o outro é o espelho.
    const path = [[0.73, 0.045], [0.8, 0.05], [0.83, 0.03], [0.92, 0.03], [0.955, 0.08], [0.97, 0.13], [1, 0.18]];
    for (const flip of [false, true]) {
      const spot = path.map(([x, y]) => (flip ? [w * (1 - x), h * (1 - y)] : [w * x, h * y]));
      for (let k = 0; k < 3; k++) {
        const off = (flip ? -1 : 1) * k * px * 4;
        const alpha = (0.5 - k * 0.14) * (0.55 + this.mid * 0.6);
        for (let i = 1; i < spot.length; i++) p.edge(spot[i - 1][0], spot[i - 1][1] + off, spot[i][0], spot[i][1] + off, px, a, alpha);
      }
      p.line(spot[0][0], spot[0][1], spot[0][0], spot[0][1], px * 8, a, 0.5 + this.beat * 0.5);
    }
    for (let i = 0; i < 26; i++) {
      const [x, y] = [hash(i + 20) * w, hash(i + 40) * h];
      if (Math.hypot(x - w / 2, y - h / 2) < u * 0.42) continue;
      const on = hash(i * 31 + Math.floor(this.t * 1.5 + hash(i) * 9)) > 0.35;
      for (let k = 0; k < 4; k++) p.rect(x, y + k * px * 3.2, u * 0.012 + hash(i * 7 + k) * u * 0.055, px, a, on ? 0.14 + this.high * 0.35 : 0.05);
    }
    for (const [x1, y1, x2, y2] of [[0, 0.1, 1, 0.03], [0, 0.72, 1, 0.73], [0.037, 0, 0.037, 0.1], [0.98, 0.35, 1, 0.35], [0, 0.99, 0.6, 0.97]]) p.edge(x1 * w, y1 * h, x2 * w, y2 * h, px, a, 0.1);
  }

  /** Anel de ondas que se desfaz para fora de um disco vazio. */
  private abismo(p: Pen, a: Rgb) {
    const [cx, cy, u] = [p.w / 2, p.h / 2, Math.min(p.w, p.h)];
    const n = 180;
    const base = 0.235 + this.bass * 0.03 + this.beat * 0.012;
    // Raio em cada direção, em frações da tela.
    const shape = (strand: number) =>
      Float32Array.from({ length: n }, (_, i) => {
        const turn = (i / n) * TAU;
        // Vai e volta na onda: o anel fecha sem emenda.
        const at = (1 - Math.abs(((i / n + strand * 0.27) % 1) * 2 - 1)) * 127;
        const [k, part] = [Math.floor(at), at % 1];
        const v = this.wave[k] * (1 - part) + this.wave[Math.min(127, k + 1)] * part;
        const slow = Math.sin(turn * 5 + this.t * 1.1 + strand * 2) * 0.02 + Math.sin(turn * 9 - this.t * 1.7 + strand) * 0.012;
        return base * (1 + slow + v * (0.13 + this.mid * 0.12) + strand * 0.012);
      });
    const strands = [0, 1, 2].map(shape);
    // Anéis soltos: guardados como linhas e redesenhados maiores e mais fracos, então continuam nítidos.
    const grow = (1.012 + this.bass * 0.02 + this.beat * 0.03) ** this.dt;
    for (const r of this.rings) r.scale *= grow;
    for (const d of this.dust) d.d *= grow ** d.v;
    this.apart += grow - 1;
    if (this.apart > 0.03) {
      this.apart = 0;
      this.rings.push({ shape: strands[this.rings.length % 3], scale: 1 });
    }
    this.rings = this.rings.filter((r) => r.scale < 3);
    this.dust = this.dust.filter((d) => d.d < d.end);
    for (let i = 0; i < (24 + this.high * 60) * this.dt && this.dust.length < 2200; i++) {
      const at = Math.random();
      const d = strands[i % 3][Math.floor(at * n)] * (1 + Math.random() ** 2 * 0.25);
      this.dust.push({ at: at * TAU, d, from: d, end: d * (1.25 + Math.random() * 1.1), v: 0.5 + Math.random() * 0.8, size: 0.5 + Math.random() * 0.8 });
    }
    const trace = (r: Float32Array, scale: number, width: number, alpha: number) => {
      let [x, y] = [cx + r[0] * scale * u, cy];
      for (let i = 1; i <= n; i++) {
        const d = r[i % n] * scale * u;
        const [x2, y2] = [cx + Math.cos((i / n) * TAU) * d, cy + Math.sin((i / n) * TAU) * d];
        p.edge(x, y, x2, y2, width, a, alpha);
        [x, y] = [x2, y2];
      }
    };
    for (const r of this.rings) trace(r.shape, r.scale, Math.max(0.8, u / 230), 0.6 * (1 - (r.scale - 1) / 2) ** 3.2);
    for (const d of this.dust) {
      const [x, y] = [cx + Math.cos(d.at) * d.d * u, cy + Math.sin(d.at) * d.d * u];
      p.line(x, y, x, y, Math.max(1, (u / 230) * d.size), a, 0.6 * (1 - (d.d - d.from) / (d.end - d.from)));
    }
    p.hole(cx, cy, Math.min(...strands.map((r) => Math.min(...r))) * u);
    strands.forEach((r, i) => trace(r, 1, Math.max(0.9, u / 200), 1 - i * 0.12));
  }

  /** Espectro em blocos sobre uma linha de luz, com faíscas caindo em perspectiva. */
  private horizonte(p: Pen, a: Rgb, b: Rgb) {
    const { w, h } = p;
    const y0 = Math.round(h * 0.57);
    // Destaque no meio, segunda cor dos lados, sumindo nas bordas. `x` de 0 a 1.
    const tone = (x: number) => blend(a, b, Math.min(1, Math.abs(x - 0.5) / 0.2));
    const near = (x: number) => Math.max(0, Math.min(1, x / 0.1, (1 - x) / 0.1));
    const n = w < 420 ? 48 : 80;
    const bw = (w * 0.92) / n;
    const unit = Math.max(2, h / 105);
    const tall = (v: number) => Math.max(1, Math.round((v * h * 0.47) / unit)) * unit;
    for (let i = 0; i < n; i++) {
      const side = Math.abs(i + 0.5 - n / 2) / (n / 2);
      // Graves no meio; vizinhos se alternam para o perfil ficar recortado.
      const k = Math.min(47, Math.floor(side * 46 + hash(i) * 2));
      const shape = (1 - side ** 2.2) * (0.62 + hash(i + 30) * 0.5);
      const [x, c] = [w * 0.04 + i * bw, tone(0.04 + (i / n) * 0.92)];
      const [v, top] = [tall(this.bands[k] * shape), tall(this.peaks[k] * shape)];
      p.rect(x, y0 - v, bw * 0.78, v, c, 0.85);
      p.rect(x, y0 - top - unit, bw * 0.78, unit, c, 0.5);
      p.rect(x, y0, bw * 0.78, v * 0.55, c, 0.12);
    }
    // Recorta as barras em blocos.
    for (let y = y0 - unit; y > 0; y -= unit) p.wipe(0, y, w, Math.max(0.8, unit * 0.36));
    // Faíscas: saem da linha e se abrem para baixo.
    for (const s of this.specks) {
      const x = (s.at - 0.5) * w * 0.8;
      const reach = h * 0.4 * (0.4 + 0.6 * (1 - Math.abs(s.at - 0.5) * 1.6));
      const end = Math.min(1, s.d + 0.05 + s.size * 0.22);
      const [x1, y1] = [w / 2 + x * (1 + s.d * 0.55), y0 + s.d * reach];
      const [c, alpha] = [tone(x1 / w), (1 - s.d) * (0.35 + this.bass * 0.65)];
      if (s.size > 0.82) p.rect(x1, y1, unit * 0.5, unit * 0.5, c, alpha);
      else p.line(x1, y1, w / 2 + x * (1 + end * 0.55), y0 + end * reach, (h / 480) * (0.6 + s.size), c, alpha);
    }
    // A linha, em pedaços para as cores mudarem ao longo dela.
    const force = 0.65 + this.bass * 0.35;
    const parts = 20;
    for (const [thick, alpha, white] of [[0.05, 0.14, 0], [0.018, 0.35, 0], [0.007, 0.95, 0.75]]) {
      for (let i = 0; i < parts; i++) {
        const [from, to] = [i / parts, (i + 1) / parts];
        const light = (x: number) => (alpha * force + this.beat * 0.1) * near(x);
        const color = (x: number) => blend(tone(x), WHITE, white * near(x) * (1 - Math.abs(x - 0.5)));
        p.edge(from * w, y0, to * w, y0, h * thick * (1 + this.beat * 0.5), color(from), light(from), color(to), light(to));
      }
    }
    const r = h * (0.05 + this.bass * 0.06);
    p.glow(w / 2, y0, r * 5, r, a, 0.6 * force);
  }

  /** Esfera em brasa sobre um terreno de arame que passa por baixo. */
  private nucleo(p: Pen, a: Rgb, b: Rgb) {
    const { w, h } = p;
    const u = Math.min(w, h);
    const [cx, cy, size] = [w / 2, h * 0.44, u * 0.98];
    p.glow(cx, cy, size * 0.62, size * 0.62, a, 0.12 + this.bass * 0.12);
    p.ball(cx, cy, size, { t: this.t, bass: this.bass, beat: this.beat, high: this.high }, a, b);
    const [rows, cols] = [15, 26];
    const run = this.t * 1.1;
    const [first, part] = [Math.floor(run), run % 1];
    const spot = (i: number, row: number): [number, number] => {
      const z = 0.3 + (row - part) * 0.42;
      const x = (i - cols / 2) * 0.42;
      const side = Math.min(1, Math.abs(x) / 3.2);
      const v = this.bands[Math.min(47, Math.floor(Math.abs(i - cols / 2) * 2.6))];
      const y = (0.1 + hash((i + 7) * 13.7 + (row + first) * 57.3) * 0.75) * side ** 1.25 * (0.45 + v * 1.1);
      return [w / 2 + ((x / z) * Math.max(w, h * 1.5)) / 3.4, h * 0.6 + ((0.62 - y) / z) * h * 0.42];
    };
    let far = Array.from({ length: cols + 1 }, (_, i) => spot(i, rows + 1));
    for (let row = rows; row >= 1; row--) {
      const deep = (row - part) / rows;
      const alpha = (1 - deep) ** 1.3 * (0.5 + this.beat * 0.25);
      const width = (u / 260) * (1 - deep) ** 1.5;
      const here = Array.from({ length: cols + 1 }, (_, i) => spot(i, row));
      for (let i = 0; i <= cols; i++) {
        p.edge(...here[i], ...far[i], width, a, alpha);
        if (i === cols) continue;
        p.edge(...here[i], ...here[i + 1], width, a, alpha);
        // Algumas diagonais: malha irregular.
        if (hash(i * 3.1 + (row + first) * 9.7) > 0.55) p.edge(...here[i], ...far[i + 1], width, a, alpha);
      }
      far = here;
    }
  }
}
