//! Peças básicas dos efeitos: filtros, atrasos e controles suavizados.

use std::f64::consts::PI;

pub fn db(v: f64) -> f64 {
    10f64.powf(v / 20.0)
}

/// Zera o que já sumiu (−600 dB). Todo valor guardado de uma amostra para a outra passa por aqui: no silêncio ele cairia
/// até os números "subnormais", que o processador calcula dezenas de vezes mais devagar, e ficaria preso neles.
pub fn settle(v: f64) -> f64 {
    if v.abs() < 1e-30 { 0.0 } else { v }
}

/// Passa-baixa de 1 polo (6 dB/oitava).
#[derive(Clone, Default)]
pub struct Lp {
    a: f64,
    y: f64,
}

impl Lp {
    pub fn new(freq: f64, fs: f64) -> Self {
        Self { a: 1.0 - (-2.0 * PI * freq.min(fs * 0.45) / fs).exp(), y: 0.0 }
    }
    /// Média móvel exponencial: chega a ~63% do valor novo em `secs`.
    pub fn time(secs: f64, fs: f64) -> Self {
        Self { a: 1.0 - (-1.0 / (secs * fs)).exp(), y: 0.0 }
    }
    pub fn run(&mut self, x: f64) -> f64 {
        self.y = settle(self.y + self.a * (x - self.y));
        self.y
    }
    pub fn set(&mut self, y: f64) {
        self.y = y;
    }
}

/// Sobe rápido e desce devagar (envelope).
#[derive(Clone)]
pub struct Env {
    up: f64,
    down: f64,
    y: f64,
}

impl Env {
    pub fn new(attack: f64, release: f64, fs: f64) -> Self {
        let a = |t: f64| 1.0 - (-1.0 / (t * fs)).exp();
        Self { up: a(attack), down: a(release), y: 0.0 }
    }
    pub fn run(&mut self, x: f64) -> f64 {
        self.y = settle(self.y + if x > self.y { self.up } else { self.down } * (x - self.y));
        self.y
    }
}

/// Biquad do Audio EQ Cookbook (Robert Bristow-Johnson), forma direta II transposta.
#[derive(Clone, Default)]
pub struct Bq {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

pub enum Kind {
    Low,
    High,
    Peak(f64),
    LowShelf(f64),
    HighShelf(f64),
    All,
    Notch,
    Band,
}

impl Bq {
    pub fn new(kind: Kind, freq: f64, q: f64, fs: f64) -> Self {
        let mut s = Self::default();
        s.tune(kind, freq, q, fs);
        s
    }

    /// Troca os coeficientes sem zerar a memória (sem estalo).
    pub fn tune(&mut self, kind: Kind, freq: f64, q: f64, fs: f64) {
        let w = 2.0 * PI * freq.min(fs * 0.45) / fs;
        let (c, al) = (w.cos(), w.sin() / (2.0 * q));
        let (b, a) = match kind {
            Kind::Low => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            Kind::High => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            Kind::Notch => ([1.0, -2.0 * c, 1.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            Kind::Band => ([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al]),
            Kind::All => ([1.0 - al, -2.0 * c, 1.0 + al], [1.0 + al, -2.0 * c, 1.0 - al]),
            Kind::Peak(g) => {
                let g = 10f64.powf(g / 40.0);
                ([1.0 + al * g, -2.0 * c, 1.0 - al * g], [1.0 + al / g, -2.0 * c, 1.0 - al / g])
            }
            Kind::LowShelf(g) | Kind::HighShelf(g) => {
                // O shelf alto é o baixo com o cosseno trocado de sinal.
                let (c, s) = if matches!(kind, Kind::LowShelf(_)) { (c, 1.0) } else { (-c, -1.0) };
                let g = 10f64.powf(g / 40.0);
                let r = 2.0 * g.sqrt() * al;
                (
                    [g * ((g + 1.0) - (g - 1.0) * c + r), s * 2.0 * g * ((g - 1.0) - (g + 1.0) * c), g * ((g + 1.0) - (g - 1.0) * c - r)],
                    [(g + 1.0) + (g - 1.0) * c + r, s * -2.0 * ((g - 1.0) + (g + 1.0) * c), (g + 1.0) + (g - 1.0) * c - r],
                )
            }
        };
        self.b = b.map(|v| v / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    pub fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = settle(self.b[1] * x - self.a[0] * y + self.z[1]);
        self.z[1] = settle(self.b[2] * x - self.a[1] * y);
        y
    }
}

/// Linha de atraso circular.
#[derive(Clone)]
pub struct Delay {
    buf: Vec<f64>,
    pos: usize,
}

impl Delay {
    pub fn ms(ms: f64, fs: f64) -> Self {
        Self { buf: vec![0.0; ((ms * fs / 1000.0).round() as usize).max(1)], pos: 0 }
    }
    /// O que entrou há `len` amostras.
    pub fn out(&self) -> f64 {
        self.buf[self.pos]
    }
    pub fn push(&mut self, x: f64) {
        self.buf[self.pos] = settle(x);
        self.pos = (self.pos + 1) % self.buf.len();
    }
    pub fn run(&mut self, x: f64) -> f64 {
        let y = self.out();
        self.push(x);
        y
    }
    /// Leitura no meio da linha (`n` amostras atrás, contando a última que entrou como 1).
    pub fn tap(&self, n: usize) -> f64 {
        let l = self.buf.len();
        self.buf[(self.pos + l - n.clamp(1, l)) % l]
    }
}

/// All-pass de Schroeder: espalha no tempo sem mudar o timbre.
#[derive(Clone)]
pub struct Diffuse {
    line: Delay,
    g: f64,
}

impl Diffuse {
    pub fn new(ms: f64, g: f64, fs: f64) -> Self {
        Self { line: Delay::ms(ms, fs), g }
    }
    pub fn run(&mut self, x: f64) -> f64 {
        let d = self.line.out();
        let v = x + self.g * d;
        self.line.push(v);
        d - self.g * v
    }
}

/// Controle que chega ao valor novo em ~20 ms, sem estalo.
#[derive(Clone)]
pub struct Smooth(Lp);

impl Smooth {
    pub fn new(v: f64, fs: f64) -> Self {
        let mut lp = Lp::time(0.02, fs);
        lp.set(v);
        Self(lp)
    }
    pub fn to(&mut self, v: f64) -> f64 {
        let y = self.0.run(v);
        if (y - v).abs() < 1e-6 {
            self.0.set(v);
            return v;
        }
        y
    }
}
