// Desenho do visualizador na placa de vídeo (WebGL2): traços e manchas de luz que se somam sobre preto, a esfera do
// "Núcleo" e o brilho em volta do que é claro. Em canvas 2D as mesmas cenas ficavam em 9 a 19 quadros por segundo.

export type Rgb = [number, number, number];
export interface Pulse {
  t: number;
  bass: number;
  beat: number;
  high: number;
}

/** Coordenadas em pixels, a partir do canto superior esquerdo. `alpha` de 0 a 1. */
export interface Pen {
  readonly w: number;
  readonly h: number;
  /** Traço de pontas redondas. */
  line(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b?: Rgb, alphaB?: number): void;
  /** Traço de pontas retas, que emenda com o seguinte sem ponto mais claro na junção. */
  edge(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b?: Rgb, alphaB?: number): void;
  /** Feixe que se afina até sumir. */
  beam(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b: Rgb, alphaB: number): void;
  rect(x: number, y: number, w: number, h: number, c: Rgb, alpha: number): void;
  glow(x: number, y: number, rx: number, ry: number, c: Rgb, alpha: number): void;
  /** Apagam o que está embaixo. */
  hole(x: number, y: number, r: number): void;
  wipe(x: number, y: number, w: number, h: number): void;
  ball(x: number, y: number, size: number, p: Pulse, a: Rgb, b: Rgb): void;
}

const HEAD = "#version 300 es\nprecision highp float;\n";
const SHAPE_V = `${HEAD}
layout(location=0) in vec4 seg; layout(location=1) in vec2 info; layout(location=2) in vec4 ca; layout(location=3) in vec4 cb;
uniform vec2 size; out vec2 at; flat out vec2 dims; flat out float mode; flat out vec4 a, b;
void main() {
  vec2 k = vec2(gl_VertexID & 1, gl_VertexID >> 1), pos;
  mode = info.y; a = ca; b = cb;
  if (mode == 2.0 || mode == 4.0) {
    at = (k * 2.0 - 1.0) * (seg.zw + 1.0); dims = seg.zw; pos = seg.xy + at;
  } else {
    vec2 d = seg.zw - seg.xy; float L = length(d); vec2 dir = L > 0.0 ? d / L : vec2(1, 0);
    float wide = max(info.x, 0.5) + 1.0, cap = mode == 0.0 ? wide : 1.0;
    at = vec2(mix(-cap, L + cap, k.x), mix(-wide, wide, k.y)); dims = vec2(L, info.x);
    pos = seg.xy + dir * at.x + vec2(-dir.y, dir.x) * at.y;
  }
  gl_Position = vec4(pos.x / size.x * 2.0 - 1.0, 1.0 - pos.y / size.y * 2.0, 0, 1);
}`;
const SHAPE_F = `${HEAD}
in vec2 at; flat in vec2 dims; flat in float mode; flat in vec4 a, b; out vec4 color;
float in01(float v) { return clamp(v, 0.0, 1.0); }
void main() {
  float cover;
  if (mode == 2.0) cover = pow(max(0.0, 1.0 - length(at / dims)), 1.85);
  else if (mode == 4.0) cover = in01(dims.x + 0.5 - length(at));
  else {
    float L = dims.x, h = max(dims.y, 0.5), ends = in01(at.x + 0.5) * in01(L - at.x + 0.5);
    if (mode == 0.0) cover = in01(h + 0.5 - length(at - vec2(clamp(at.x, 0.0, L), 0)));
    else if (mode == 3.0) cover = in01(h * (1.0 - at.x / max(L, 1.0)) + 0.5 - abs(at.y)) * ends;
    else cover = in01(h + 0.5 - abs(at.y)) * ends;
    cover *= dims.y / h;
  }
  if (mode >= 4.0) { color = vec4(0, 0, 0, cover); return; }
  vec4 c = mode == 2.0 ? a : mix(a, b, in01(at.x / max(dims.x, 1.0)));
  color = vec4(c.rgb * c.a * cover, 0);
}`;
const FULL_V = `${HEAD}
uniform vec4 box; out vec2 uv;
void main() { uv = vec2(gl_VertexID & 1, gl_VertexID >> 1); gl_Position = vec4(mix(box.xy, box.zw, uv), 0, 1); }`;
const BALL_F = `${HEAD}
uniform float t, bass, beat, high; uniform vec3 a, b; in vec2 uv; out vec4 color;
float hash(vec3 p) { p = fract(p * vec3(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }
float noise(vec3 p) {
  // p - i, e não fract(p): em cima do zero os dois discordam e aparece um risco.
  vec3 i = floor(p), f = p - i; f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(hash(i), hash(i + vec3(1,0,0)), f.x), mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x), mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float fbm(vec3 p) { float v = 0.0, k = 0.5; for (int i = 0; i < 5; i++) { v += k * noise(p); p = p * 2.03 + 7.1; k *= 0.5; } return v; }
void main() {
  vec2 p = (uv * 2.0 - 1.0) * 1.12;
  // Borda rasgada, que se abre com o grave.
  float rag = fbm(vec3(p * 3.2, t * 0.35)) - 0.5;
  float r = length(p) / (0.80 + bass * 0.14 + beat * 0.05) + rag * (0.28 + beat * 0.25);
  float alpha = 1.0 - smoothstep(0.985, 1.0, r);
  if (alpha <= 0.0) { color = vec4(0.0); return; }
  float z = sqrt(max(0.0, 1.0 - min(r, 1.0) * min(r, 1.0)));
  vec3 n = vec3(p, z);
  float c = cos(t * 0.22), s = sin(t * 0.22);
  n.xz = mat2(c, -s, s, c) * n.xz;
  vec3 warp = vec3(fbm(n * 1.7 + t * 0.12), fbm(n * 1.7 + 4.0), fbm(n * 1.7 - t * 0.1 + 9.0));
  float body = fbm(n * 2.0 + warp * 1.6);
  float vein = 1.0 - abs(2.0 * fbm(n * 2.6 + warp * 2.2 + t * 0.06) - 1.0);
  float fire = smoothstep(0.46, 0.70, body);
  float hot = pow(vein, 14.0) * (0.25 + fire);
  // Crateras apagadas, veias acesas e centro mais quente.
  vec3 col = a * (0.13 + 0.10 * z + fire * (0.42 + bass * 0.3));
  col += mix(a, b, 0.55) * hot * (0.55 + bass * 0.7);
  col += b * pow(hot, 2.0) * (0.25 + beat * 0.5 + high * 0.4);
  col *= 0.72 + 0.4 * z;
  color = vec4(min(col, 1.0) * alpha, alpha);
}`;
const COPY_F = `${HEAD} uniform sampler2D src; in vec2 uv; out vec4 color; void main() { color = texture(src, uv); }`;
const BLUR_F = `${HEAD}
uniform sampler2D src; uniform vec2 dir; in vec2 uv; out vec4 color;
void main() {
  vec3 sum = vec3(0); float all = 0.0;
  for (int i = -7; i <= 7; i++) { float k = exp(-float(i * i) / 24.0); sum += texture(src, uv + dir * float(i)).rgb * k; all += k; }
  color = vec4(sum / all, 1);
}`;
const FINAL_F = `${HEAD}
uniform sampler2D src, near, far; uniform vec3 bg; uniform float beat; in vec2 uv; out vec4 color;
void main() {
  vec3 c = bg + texture(src, uv).rgb + texture(near, uv).rgb * (0.45 + beat * 0.15) + texture(far, uv).rgb * (0.55 + beat * 0.15);
  // Grão invisível contra faixas nos degradês.
  float n = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
  color = vec4(c + n / 255.0, 1);
}`;

interface Target {
  fb: WebGLFramebuffer;
  tex: WebGLTexture;
  w: number;
  h: number;
}
const FLOATS = 14;
const BALL = 384;

export class Light implements Pen {
  w = 0;
  h = 0;
  private gl: WebGL2RenderingContext | null;
  private made: { shape: WebGLProgram; ball: WebGLProgram; copy: WebGLProgram; blur: WebGLProgram; final: WebGLProgram; vao: WebGLVertexArrayObject; empty: WebGLVertexArrayObject; buffer: WebGLBuffer } | null = null;
  private targets: Record<string, Target> = {};
  private data = new Float32Array(FLOATS * 4096);
  private n = 0;

  constructor(private canvas: HTMLCanvasElement) {
    this.gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, powerPreference: "low-power" });
    // A placa de vídeo reiniciou (driver, suspensão): deixa o contexto voltar e refaz tudo no próximo quadro.
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.made = null;
      this.targets = {};
    });
  }

  /** false: esta máquina não tem WebGL2. */
  get works() {
    return !!this.gl;
  }

  /** Limpa e devolve se dá para desenhar agora. */
  begin(): boolean {
    const gl = this.gl;
    [this.w, this.h, this.n] = [this.canvas.width, this.canvas.height, 0];
    if (!gl || gl.isContextLost() || !this.w || !this.h) return false;
    this.made ??= this.make(gl);
    this.into(this.target("art", this.w, this.h));
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return true;
  }

  /** Soma o brilho e mostra. */
  end(bg: Rgb, beat: number) {
    const gl = this.gl!;
    this.flush();
    gl.disable(gl.BLEND);
    gl.bindVertexArray(this.made!.empty);
    const u = Math.min(this.w, this.h);
    let src = this.target("art", this.w, this.h);
    for (const [name, k, soft] of [["near", 4, 45], ["far", 12, 14]] as const) {
      const [w, h] = [Math.max(1, Math.ceil(this.w / k)), Math.max(1, Math.ceil(this.h / k))];
      const [one, two] = [this.target(name, w, h), this.target(name + "2", w, h)];
      this.pass(this.made!.copy, one, { src });
      // Distância entre amostras para o desfoque acompanhar o tamanho da tela.
      const step = Math.max(0.35, u / k / soft / 3.4);
      this.pass(this.made!.blur, two, { src: one }, { dir: [step / w, 0] });
      this.pass(this.made!.blur, one, { src: two }, { dir: [0, step / h] });
      src = one;
    }
    this.pass(this.made!.final, null, { src: this.targets.art, near: this.targets.near, far: this.targets.far }, { bg, beat: [beat] });
  }

  line(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b = a, alphaB = alphaA) {
    this.add(x1, y1, x2, y2, width / 2, 0, a, alphaA, b, alphaB);
  }
  edge(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b = a, alphaB = alphaA) {
    this.add(x1, y1, x2, y2, width / 2, 1, a, alphaA, b, alphaB);
  }
  beam(x1: number, y1: number, x2: number, y2: number, width: number, a: Rgb, alphaA: number, b: Rgb, alphaB: number) {
    this.add(x1, y1, x2, y2, width / 2, 3, a, alphaA, b, alphaB);
  }
  rect(x: number, y: number, w: number, h: number, c: Rgb, alpha: number) {
    this.add(x, y + h / 2, x + w, y + h / 2, h / 2, 1, c, alpha, c, alpha);
  }
  glow(x: number, y: number, rx: number, ry: number, c: Rgb, alpha: number) {
    this.add(x, y, rx, ry, 0, 2, c, alpha, c, alpha);
  }
  hole(x: number, y: number, r: number) {
    this.add(x, y, r, r, 0, 4, [0, 0, 0], 1, [0, 0, 0], 1);
  }
  wipe(x: number, y: number, w: number, h: number) {
    this.add(x, y + h / 2, x + w, y + h / 2, h / 2, 5, [0, 0, 0], 1, [0, 0, 0], 1);
  }

  /** Calculada em tamanho fixo e ampliada: o custo não cresce com a tela. */
  ball(x: number, y: number, size: number, p: Pulse, a: Rgb, b: Rgb) {
    const gl = this.gl!;
    this.flush();
    gl.disable(gl.BLEND);
    gl.bindVertexArray(this.made!.empty);
    const px = Math.min(BALL, Math.max(64, Math.round(size)));
    const ball = this.target("ball", px, px);
    this.pass(this.made!.ball, ball, {}, { t: [p.t], bass: [p.bass], beat: [p.beat], high: [p.high], a, b });
    gl.enable(gl.BLEND);
    const at = (v: number, all: number) => (v / all) * 2 - 1;
    this.pass(this.made!.copy, this.targets.art, { src: ball }, {}, [at(x - size / 2, this.w), -at(y + size / 2, this.h), at(x + size / 2, this.w), -at(y - size / 2, this.h)]);
  }

  private add(x1: number, y1: number, x2: number, y2: number, half: number, mode: number, a: Rgb, alphaA: number, b: Rgb, alphaB: number) {
    const i = this.n++ * FLOATS;
    if (i + FLOATS > this.data.length) {
      const more = new Float32Array(this.data.length * 2);
      more.set(this.data);
      this.data = more;
    }
    const d = this.data;
    d[i] = x1;
    d[i + 1] = y1;
    d[i + 2] = x2;
    d[i + 3] = y2;
    d[i + 4] = half;
    d[i + 5] = mode;
    d[i + 6] = a[0];
    d[i + 7] = a[1];
    d[i + 8] = a[2];
    d[i + 9] = Math.min(1, Math.max(0, alphaA));
    d[i + 10] = b[0];
    d[i + 11] = b[1];
    d[i + 12] = b[2];
    d[i + 13] = Math.min(1, Math.max(0, alphaB));
  }

  private flush() {
    if (!this.n) return;
    const [gl, m] = [this.gl!, this.made!];
    this.into(this.targets.art);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(m.shape);
    gl.uniform2f(gl.getUniformLocation(m.shape, "size"), this.w, this.h);
    gl.bindVertexArray(m.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, m.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.data.subarray(0, this.n * FLOATS), gl.STREAM_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.n);
    this.n = 0;
  }

  private pass(program: WebGLProgram, to: Target | null, textures: Record<string, Target>, values: Record<string, number[]> = {}, box = [-1, -1, 1, 1]) {
    const gl = this.gl!;
    this.into(to);
    gl.useProgram(program);
    const at = (n: string) => gl.getUniformLocation(program, n);
    Object.entries(textures).forEach(([name, t], i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, t.tex);
      gl.uniform1i(at(name), i);
    });
    for (const [name, v] of Object.entries(values)) {
      if (v.length === 1) gl.uniform1f(at(name), v[0]);
      else if (v.length === 2) gl.uniform2fv(at(name), v);
      else gl.uniform3fv(at(name), v);
    }
    gl.uniform4fv(at("box"), box);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  private into(t: Target | null) {
    const gl = this.gl!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, t?.fb ?? null);
    gl.viewport(0, 0, t?.w ?? this.w, t?.h ?? this.h);
  }

  private target(name: string, w: number, h: number): Target {
    const gl = this.gl!;
    const old = this.targets[name];
    if (old?.w === w && old.h === h) return old;
    if (old) {
      gl.deleteTexture(old.tex);
      gl.deleteFramebuffer(old.fb);
    }
    const [tex, fb] = [gl.createTexture()!, gl.createFramebuffer()!];
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.LINEAR);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    return (this.targets[name] = { fb, tex, w, h });
  }

  private make(gl: WebGL2RenderingContext) {
    const program = (vert: string, frag: string) => {
      const p = gl.createProgram()!;
      for (const [type, src] of [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]] as const) {
        const s = gl.createShader(type)!;
        gl.shaderSource(s, src);
        gl.compileShader(s);
        gl.attachShader(p, s);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) console.error("Visualizador:", gl.getProgramInfoLog(p));
      return p;
    };
    const [vao, empty, buffer] = [gl.createVertexArray()!, gl.createVertexArray()!, gl.createBuffer()!];
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    [[4, 0], [2, 4], [4, 6], [4, 10]].forEach(([count, from], i) => {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, count, gl.FLOAT, false, FLOATS * 4, from * 4);
      gl.vertexAttribDivisor(i, 1);
    });
    return { shape: program(SHAPE_V, SHAPE_F), ball: program(FULL_V, BALL_F), copy: program(FULL_V, COPY_F), blur: program(FULL_V, BLUR_F), final: program(FULL_V, FINAL_F), vao, empty, buffer };
  }
}
