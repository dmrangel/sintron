//! Muda o tom sem mudar a velocidade: lê o som um pouco mais rápido ou devagar e, quando o atraso
//! sai da faixa, pula para um trecho parecido (o de maior correlação) com uma emenda curta.

const SIZE: usize = 16384;
const MASK: usize = SIZE - 1;
const FADE: usize = 480;
/// O pulo cobre ao menos um período dos graves (2800 amostras = 17 Hz a 48 kHz).
const JUMP: std::ops::Range<usize> = 800..2800;
const NEAR: f64 = 1100.0;
const FAR: f64 = 4200.0;

pub struct Pitch {
    buf: Vec<[f64; 2]>,
    /// Quantas amostras já entraram.
    written: usize,
    /// Atraso da leitura em relação à escrita.
    delay: f64,
    /// Emenda em curso: atraso da leitura antiga e quantas amostras faltam.
    old: Option<(f64, usize)>,
}

impl Pitch {
    pub fn new() -> Self {
        Self { buf: vec![[0.0; 2]; SIZE], written: 0, delay: 2000.0, old: None }
    }

    /// Interpolação cúbica (Hermite) entre amostras.
    fn read(&self, delay: f64) -> [f64; 2] {
        let pos = (self.written + SIZE) as f64 - delay;
        let (i, t) = (pos.floor() as usize, pos.fract());
        let at = |k: usize| self.buf[(i + k + SIZE - 1) & MASK];
        let (a, b, c, d) = (at(0), at(1), at(2), at(3));
        [0, 1].map(|ch| {
            let (a, b, c, d) = (a[ch], b[ch], c[ch], d[ch]);
            let c1 = 0.5 * (c - a);
            let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
            let c3 = 0.5 * (d - a) + 1.5 * (b - c);
            ((c3 * t + c2) * t + c1) * t + b
        })
    }

    /// O pulo (em amostras) que melhor encaixa com o que está tocando.
    fn best_jump(&self, sign: f64) -> usize {
        let mono = |delay: f64| {
            let s = self.buf[((self.written + SIZE) - delay as usize) & MASK];
            s[0] + s[1]
        };
        let score = |j: usize| {
            let (mut xy, mut yy) = (0.0, 1e-9);
            for k in (0..1000).step_by(5) {
                let (x, y) = (mono(self.delay - k as f64), mono(self.delay + sign * j as f64 - k as f64));
                xy += x * y;
                yy += y * y;
            }
            xy / f64::sqrt(yy)
        };
        let best = |r: &mut dyn Iterator<Item = usize>| r.map(|j| (j, score(j))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
        let j = best(&mut JUMP.step_by(5));
        best(&mut (j.saturating_sub(4)..=j + 4))
    }

    pub fn run(&mut self, x: [f64; 2], ratio: f64) -> [f64; 2] {
        self.buf[self.written & MASK] = x;
        self.written += 1;
        // A leitura anda `ratio` amostras enquanto a escrita anda 1.
        self.delay += 1.0 - ratio;
        if self.old.is_none() && self.written > SIZE {
            let sign = if self.delay > FAR { -1.0 } else if self.delay < NEAR { 1.0 } else { 0.0 };
            if sign != 0.0 {
                let j = self.best_jump(sign) as f64;
                self.old = Some((self.delay, FADE));
                self.delay += sign * j;
            }
        }
        let y = self.read(self.delay);
        let Some((d, left)) = self.old else { return y };
        let d = d + 1.0 - ratio;
        let z = self.read(d);
        self.old = (left > 1).then_some((d, left - 1));
        let t = left as f64 / FADE as f64;
        [y[0] + (z[0] - y[0]) * t, y[1] + (z[1] - y[1]) * t]
    }
}
