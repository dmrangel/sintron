// Cenas do visualizador, desenhadas em canvas 2D com os dados de src-tauri/src/vis.rs. Desenhos próprios.
// As cores vêm dos tokens --app-vis-* (tokens.css); com o tema adaptativo, da capa.
import { invoke } from "@tauri-apps/api/core";
import { ref, watch } from "vue";

export interface Frame {
  /** 48 faixas, dos graves aos agudos, 0 a 255. */
  bands: number[];
  /** 128 pontos da onda, -127 a 127. */
  wave: number[];
}

export const STYLES = [
  { id: "furia", label: "Fúria" },
  { id: "nebulosa", label: "Nebulosa morta" },
  { id: "cidade", label: "Megacidade" },
  { id: "sinal", label: "Sinal perdido" },
  { id: "vigia", label: "Vigilância" },
] as const;
export type StyleId = (typeof STYLES)[number]["id"];

export const shown = ref(localStorage.getItem("vis") !== "off");
export const style = ref<StyleId>(STYLES.find((s) => s.id === localStorage.getItem("vis-style"))?.id ?? "furia");
watch(shown, (on) => localStorage.setItem("vis", on ? "on" : "off"));
watch(style, (id) => localStorage.setItem("vis-style", id));

export const setFps = (fps: number) => invoke<void>("visualizer", { fps });

export interface Colors {
  bg: string;
  a: string;
  b: string;
}

const TAU = Math.PI * 2;
/** Sorteio fixo por posição: o prédio e a janela ficam no lugar de um quadro para o outro. */
const hash = (n: number) => {
  const s = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return s - Math.floor(s);
};

/** O que sobra entre um quadro e outro. */
export class Scene {
  readonly bands = new Float32Array(48);
  wave: number[] = new Array(128).fill(0);
  bass = 0;
  mid = 0;
  high = 0;
  /** 1 na batida, caindo em seguida. */
  beat = 0;
  private slow = 0;
  private t = 0;
  private dt = 1;
  private sparks: { x: number; y: number; vx: number; vy: number; life: number }[] = [];
  private trail = document.createElement("canvas");

  /** `seconds` desde o quadro anterior. */
  feed(f: Frame, seconds: number) {
    const s = Math.min(Math.max(seconds, 0.001), 0.1);
    this.dt = s * 30;
    this.t += s;
    for (let i = 0; i < 48; i++) {
      const v = (f.bands[i] ?? 0) / 255;
      this.bands[i] += (v - this.bands[i]) * Math.min(1, (v > this.bands[i] ? 0.7 : 0.18) * this.dt);
    }
    const mean = (a: number, b: number) => this.bands.subarray(a, b).reduce((x, y) => x + y, 0) / (b - a);
    [this.bass, this.mid, this.high] = [mean(0, 10), mean(10, 30), mean(30, 48)];
    if (this.bass > this.slow * 1.18 + 0.03 && this.beat < 0.3) this.beat = 1;
    this.beat *= 0.86 ** this.dt;
    this.slow += (this.bass - this.slow) * Math.min(1, 0.08 * this.dt);
    this.wave = f.wave;
  }

  draw(c: CanvasRenderingContext2D, id: StyleId, col: Colors) {
    const { width: w, height: h } = c.canvas;
    if (!w || !h) return;
    c.save();
    c.lineCap = "round";
    c.lineJoin = "round";
    this[id](c, w, h, col);
    c.restore();
  }

  /** Redesenha o quadro anterior ampliado, girado e mais fraco: os rastros. */
  private echo(c: CanvasRenderingContext2D, w: number, h: number, col: Colors, zoom: number, turn: number, keep: number) {
    if (this.trail.width !== w || this.trail.height !== h) [this.trail.width, this.trail.height] = [w, h];
    const old = this.trail.getContext("2d");
    if (old) {
      old.globalCompositeOperation = "copy";
      old.drawImage(c.canvas, 0, 0);
    }
    c.fillStyle = col.bg;
    c.fillRect(0, 0, w, h);
    c.save();
    c.globalAlpha = keep ** this.dt;
    c.translate(w / 2, h / 2);
    c.rotate(turn * this.dt);
    const z = 1 + zoom * this.dt;
    c.scale(z, z);
    c.drawImage(this.trail, -w / 2, -h / 2);
    c.restore();
  }

  /** Filamentos em brasa saindo de um núcleo. */
  private furia(c: CanvasRenderingContext2D, w: number, h: number, col: Colors) {
    this.echo(c, w, h, col, 0.03 + this.beat * 0.05, 0.006 + this.mid * 0.02, 0.86);
    const r = Math.min(w, h);
    c.translate(w / 2, h / 2);
    c.globalCompositeOperation = "lighter";
    c.lineWidth = Math.max(0.6, r / 420);
    for (let i = 0; i < 72; i++) {
      const v = this.bands[i % 48];
      if (v < 0.04) continue;
      const turn = (i / 72) * TAU + this.t * 0.15;
      const bend = Math.sin(this.t * 1.3 + i * 1.7) * 0.9;
      const [near, far] = [r * 0.05 * (1 + this.bass), r * (0.08 + v * 0.62)];
      c.strokeStyle = i % 3 ? col.a : col.b;
      c.globalAlpha = 0.25 + v * 0.6;
      c.beginPath();
      c.moveTo(Math.cos(turn) * near, Math.sin(turn) * near);
      for (let k = 1; k <= 6; k++) {
        const d = near + ((far - near) * k) / 6;
        const jag = (this.wave[(i * 5 + k * 9) % 128] ?? 0) / 127;
        const at = turn + (bend * k * k) / 36 + jag * 0.35;
        c.lineTo(Math.cos(at) * d, Math.sin(at) * d);
      }
      c.stroke();
    }
    c.globalAlpha = 0.25 + this.beat * 0.4;
    c.fillStyle = col.b;
    c.beginPath();
    c.arc(0, 0, r * (0.015 + this.bass * 0.05), 0, TAU);
    c.fill();
  }

  /** Osciloscópio voando entre destroços. */
  private nebulosa(c: CanvasRenderingContext2D, w: number, h: number, col: Colors) {
    this.echo(c, w, h, col, 0.022, Math.sin(this.t * 0.2) * 0.012, 0.93);
    const r = Math.min(w, h);
    c.translate(w / 2 + Math.sin(this.t * 0.37) * w * 0.18, h / 2 + Math.cos(this.t * 0.29) * h * 0.18);
    c.globalCompositeOperation = "lighter";
    if (this.beat > 0.8) {
      for (let i = 0; i < 14 && this.sparks.length < 160; i++) {
        const [turn, v] = [Math.random() * TAU, (0.004 + Math.random() * 0.012) * r];
        this.sparks.push({ x: 0, y: 0, vx: Math.cos(turn) * v, vy: Math.sin(turn) * v, life: 1 });
      }
    }
    this.sparks = this.sparks.filter((p) => (p.life -= 0.014 * this.dt) > 0);
    c.fillStyle = col.b;
    for (const p of this.sparks) {
      p.x += p.vx * this.dt;
      p.y += p.vy * this.dt;
      c.globalAlpha = p.life;
      const size = Math.max(1, (r / 220) * p.life);
      c.fillRect(p.x, p.y, size, size);
    }
    c.rotate(this.t * 0.25);
    c.strokeStyle = col.a;
    c.lineWidth = Math.max(1, r / 260);
    c.globalAlpha = 0.35 + Math.min(0.5, this.mid + this.beat * 0.2);
    for (const side of [1, -1]) {
      c.beginPath();
      this.wave.forEach((v, i) => {
        const x = (i / 127 - 0.5) * r * 1.1;
        const y = side * ((v / 127) * r * 0.34 + Math.sin((i / 127) * Math.PI) * r * 0.08);
        i ? c.lineTo(x, y) : c.moveTo(x, y);
      });
      c.stroke();
    }
  }

  /** Torres medindo o som, sob fumaça e chuva. */
  private cidade(c: CanvasRenderingContext2D, w: number, h: number, col: Colors) {
    c.fillStyle = col.bg;
    c.fillRect(0, 0, w, h);
    const glow = c.createRadialGradient(w * 0.68, h * 0.42, 0, w * 0.68, h * 0.42, h * (0.55 + this.bass * 0.5));
    glow.addColorStop(0, col.a);
    glow.addColorStop(1, "transparent");
    c.globalAlpha = 0.3 + this.bass * 0.45;
    c.fillStyle = glow;
    c.fillRect(0, 0, w, h);
    c.globalAlpha = 0.85;
    c.fillStyle = col.a;
    c.beginPath();
    c.arc(w * 0.68, h * 0.42, h * (0.13 + this.bass * 0.03), 0, TAU);
    c.fill();
    // Holofotes.
    c.fillStyle = col.b;
    for (const [at, speed] of [[0.18, 0.31], [0.86, -0.23]]) {
      const turn = -Math.PI / 2 + Math.sin(this.t * speed) * 0.7;
      c.globalAlpha = 0.07 + this.high * 0.15;
      c.beginPath();
      c.moveTo(w * at, h);
      c.lineTo(w * at + Math.cos(turn - 0.06) * h * 1.6, h + Math.sin(turn - 0.06) * h * 1.6);
      c.lineTo(w * at + Math.cos(turn + 0.06) * h * 1.6, h + Math.sin(turn + 0.06) * h * 1.6);
      c.fill();
    }
    // Prédios ao fundo, apagados.
    const far = Math.ceil(w / (h * 0.09));
    for (let i = 0; i < far; i++) {
      const top = h * (0.35 + hash(i) * 0.3);
      c.globalAlpha = 0.75;
      c.fillStyle = col.bg;
      c.fillRect((i * w) / far, top, w / far + 1, h - top);
    }
    const n = 24;
    const bw = w / n;
    const cell = Math.max(3, bw / 5);
    for (let i = 0; i < n; i++) {
      const v = (this.bands[i * 2] + this.bands[i * 2 + 1]) / 2;
      const top = h * (0.93 - v * 0.72 - hash(i + 50) * 0.08);
      c.globalAlpha = 1;
      c.fillStyle = col.bg;
      c.fillRect(i * bw, top, bw - 1, h - top);
      c.globalAlpha = 0.35 + v * 0.5;
      c.fillStyle = col.a;
      c.fillRect(i * bw, top, bw - 1, Math.max(1, h / 240));
      c.fillStyle = col.b;
      // Contadas a partir do chão: o prédio cresce e as janelas não andam.
      for (let row = 1; h - row * cell * 1.6 > top + cell; row++) {
        for (let k = 0; k < 4; k++) {
          const lit = hash(i * 97 + row * 13 + k * 7);
          if (lit < 0.55) continue;
          c.globalAlpha = (0.15 + v * 0.7) * (lit > 0.97 && Math.sin(this.t * 9 + i) > 0 ? 0.2 : 1);
          c.fillRect(i * bw + bw * 0.1 + (k * bw) / 4.6, h - row * cell * 1.6, cell * 0.6, cell * 0.8);
        }
      }
    }
    // Chuva.
    c.strokeStyle = col.b;
    c.lineWidth = 1;
    c.globalAlpha = 0.16;
    c.beginPath();
    for (let i = 0; i < 70; i++) {
      const y = ((hash(i + 200) + this.t * (0.7 + hash(i) * 0.5)) % 1) * h * 1.1;
      const x = hash(i + 400) * w * 1.1 - y * 0.08;
      c.moveTo(x, y);
      c.lineTo(x - h * 0.004, y + h * 0.05);
    }
    c.stroke();
  }

  /** Monitor velho recebendo uma transmissão que falha. */
  private sinal(c: CanvasRenderingContext2D, w: number, h: number, col: Colors) {
    this.echo(c, w, h, col, 0, 0, 0.6);
    const shift = (1 + this.beat * 7) * (w / 320);
    c.globalCompositeOperation = "lighter";
    c.lineWidth = Math.max(1, h / 130);
    for (const [color, dx] of [[col.a, -shift], [col.b, shift]] as const) {
      c.strokeStyle = color;
      c.globalAlpha = 0.85;
      c.beginPath();
      this.wave.forEach((v, i) => {
        const [x, y] = [(i / 127) * w + dx, h / 2 + (v / 127) * h * 0.42];
        i ? c.lineTo(x, y) : c.moveTo(x, y);
      });
      c.stroke();
      c.fillStyle = color;
      c.globalAlpha = 0.3;
      for (let i = 0; i < 48; i++) {
        const v = Math.round(this.bands[i] * 10) / 10;
        c.fillRect((i / 48) * w + dx, h - v * h * 0.3, w / 48 - 2, v * h * 0.3);
      }
    }
    if (this.bass + this.mid + this.high < 0.02) {
      c.globalAlpha = 0.8;
      c.fillStyle = col.a;
      c.font = `700 ${Math.round(h * 0.13)}px ui-monospace, Consolas, monospace`;
      c.textAlign = "center";
      c.fillText("SEM SINAL", w / 2, h * 0.4);
    }
    c.globalCompositeOperation = "source-over";
    // Faixas da imagem fora do lugar, na batida.
    if (this.beat > 0.15) {
      for (let i = 0; i < 5; i++) {
        const [y, tall] = [Math.random() * h * 0.9, Math.max(1, h * (0.02 + Math.random() * 0.06))];
        c.globalAlpha = 1;
        c.drawImage(c.canvas, 0, y, w, tall, (Math.random() - 0.5) * w * 0.2 * this.beat, y, w, tall);
      }
    }
    c.fillStyle = col.a;
    c.globalAlpha = 0.25;
    for (let i = 0; i < 40 * (0.3 + this.high); i++) c.fillRect(Math.random() * w, Math.random() * h, w / 160, 1);
    c.fillStyle = col.bg;
    c.globalAlpha = 0.4;
    const line = Math.max(2, Math.round(h / 120));
    for (let y = 0; y < h; y += line * 2) c.fillRect(0, y, w, line);
  }

  /** Um olho que acompanha a música. */
  private vigia(c: CanvasRenderingContext2D, w: number, h: number, col: Colors) {
    this.echo(c, w, h, col, 0, 0, 0.72);
    const r = Math.min(w, h) * 0.46;
    c.translate(w / 2, h / 2);
    c.strokeStyle = col.a;
    c.lineWidth = Math.max(0.5, r / 260);
    c.globalAlpha = 0.18;
    c.beginPath();
    for (const k of [0.45, 0.72, 1]) {
      c.moveTo(r * k, 0);
      c.arc(0, 0, r * k, 0, TAU);
    }
    c.moveTo(-w / 2, 0);
    c.lineTo(w / 2, 0);
    c.moveTo(0, -h / 2);
    c.lineTo(0, h / 2);
    c.stroke();
    // Varredura.
    const sweep = this.t * 0.9;
    c.fillStyle = col.a;
    c.globalAlpha = 0.1;
    c.beginPath();
    c.moveTo(0, 0);
    c.arc(0, 0, r, sweep - 0.5, sweep);
    c.fill();
    // Íris.
    const [gx, gy] = [Math.sin(this.t * 0.6) * r * 0.08, Math.sin(this.t * 0.43) * r * 0.05];
    c.translate(gx, gy);
    c.lineWidth = Math.max(1, r / 70);
    for (let i = 0; i < 96; i++) {
      const v = this.bands[i < 48 ? i : 95 - i];
      const turn = (i / 96) * TAU + Math.PI / 2;
      const near = r * (0.24 + this.bass * 0.08);
      const far = near + r * (0.02 + v * 0.48);
      c.strokeStyle = v > 0.62 ? col.b : col.a;
      c.globalAlpha = 0.3 + v * 0.7;
      c.beginPath();
      c.moveTo(Math.cos(turn) * near, Math.sin(turn) * near);
      c.lineTo(Math.cos(turn) * far, Math.sin(turn) * far);
      c.stroke();
    }
    c.globalAlpha = 0.85;
    c.fillStyle = col.b;
    c.beginPath();
    c.arc(0, 0, r * (0.05 + this.bass * 0.1 + this.beat * 0.03), 0, TAU);
    c.fill();
    c.translate(-gx, -gy);
    // Alvos marcados.
    c.strokeStyle = col.b;
    c.lineWidth = Math.max(1, r / 160);
    for (let i = 0; i < 4; i++) {
      const v = this.bands[8 + i * 10];
      if (v < 0.35) continue;
      const step = Math.floor(this.t / 3) * 7 + i;
      const [turn, d, size] = [hash(step) * TAU, r * (0.6 + hash(step + 9) * 0.35), r * 0.06];
      c.globalAlpha = v;
      c.strokeRect(Math.cos(turn) * d - size / 2, Math.sin(turn) * d - size / 2, size, size);
    }
  }
}
