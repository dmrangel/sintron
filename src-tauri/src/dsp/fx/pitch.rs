//! Muda o tom sem mudar a velocidade: lê o som um pouco mais rápido ou devagar e, quando o atraso cresce,
//! pula para um trecho parecido com uma emenda curta. O pulo mexe no tempo da música: por isso é o menor
//! que encaixe bem, e nunca passa por cima de um ataque (a batida sumiria, dobraria ou sairia fora de hora).

const SIZE: usize = 16384;
const MASK: usize = SIZE - 1;
const FADE: usize = 480;
/// De quantas em quantas amostras procura um bom lugar para pular.
const CHECK: usize = 240;
/// Trecho comparado para decidir se encaixa.
const WINDOW: usize = 640;
/// Blocos em que os ataques são procurados.
const BLOCK: usize = 128;
const BLOCKS: usize = SIZE / BLOCK;
const MIN_JUMP: usize = 240;

/// Faixa do atraso (e maior pulo), em amostras a 48 kHz.
struct Range {
    near: f64,
    far: f64,
    jump: usize,
}
/// Mudança pequena (432 Hz): sobra tempo para esperar um bom lugar; pulo de no máximo 25 ms.
const FINE: Range = Range { near: 700.0, far: 2400.0, jump: 1200 };
/// Semitons: os pulos são muitos, e o maior cobre um período dos graves (2800 amostras = 17 Hz).
const WIDE: Range = Range { near: 1100.0, far: 4200.0, jump: 2800 };

pub struct Pitch {
    buf: Vec<[f64; 2]>,
    /// Quantas amostras já entraram.
    written: usize,
    /// Atraso da leitura em relação à escrita.
    delay: f64,
    /// Emenda em curso: atraso da leitura antiga, quantas amostras faltam e a semelhança dos trechos.
    old: Option<(f64, usize, f64)>,
    /// Blocos do buffer em que começa um ataque.
    attack: [bool; BLOCKS],
    /// Energia dos agudos no bloco atual e a média dos anteriores.
    energy: f64,
    usual: f64,
}

impl Pitch {
    pub fn new() -> Self {
        Self { buf: vec![[0.0; 2]; SIZE], written: 0, delay: 2000.0, old: None, attack: [false; BLOCKS], energy: 0.0, usual: 0.0 }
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

    fn write(&mut self, x: [f64; 2]) {
        let last = self.buf[self.written.wrapping_sub(1) & MASK];
        self.buf[self.written & MASK] = x;
        self.energy += (x[0] - last[0]).powi(2) + (x[1] - last[1]).powi(2);
        self.written += 1;
        if self.written % BLOCK == 0 {
            self.attack[(self.written / BLOCK - 1) % BLOCKS] = self.energy > 4.0 * self.usual + 1e-7;
            self.usual = super::blocks::settle(self.usual + (self.energy - self.usual) * 0.2);
            self.energy = 0.0;
        }
    }

    /// Algum ataque entre estes dois atrasos (do mais antigo ao mais novo)?
    fn attacked(&self, from: f64, to: f64) -> bool {
        let block = |delay: f64| (self.written + SIZE - delay.max(1.0) as usize) / BLOCK;
        (block(from)..=block(to)).any(|b| self.attack[b % BLOCKS])
    }

    /// Quanto o trecho lido agora se parece com o de `jump` amostras adiante ou atrás (1 = igual).
    fn likeness(&self, sign: f64, jump: usize) -> f64 {
        let at = |delay: f64| self.written + SIZE - delay as usize;
        let (a, b) = (at(self.delay), at(self.delay + sign * jump as f64));
        let (mut xy, mut xx, mut yy) = (1e-9, 1e-9, 1e-9);
        for k in (0..WINDOW).step_by(4) {
            let (x, y) = (self.buf[(a + k) & MASK], self.buf[(b + k) & MASK]);
            xy += x[0] * y[0] + x[1] * y[1];
            xx += x[0] * x[0] + x[1] * x[1];
            yy += y[0] * y[0] + y[1] * y[1];
        }
        xy / f64::sqrt(xx * yy)
    }

    /// O melhor pulo até `max` amostras, com a semelhança.
    fn best_jump(&self, sign: f64, max: usize) -> (usize, f64) {
        let best = |r: &mut dyn Iterator<Item = usize>| r.map(|j| (j, self.likeness(sign, j))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let (j, _) = best(&mut (MIN_JUMP..=max).step_by(5));
        best(&mut (j.saturating_sub(4).max(MIN_JUMP)..=(j + 4).min(max)))
    }

    /// Pula se achar um bom lugar. Quanto mais perto do fim da faixa, menos exigente.
    fn look(&mut self, ratio: f64) {
        let r = if (ratio - 1.0).abs() < 0.03 { FINE } else { WIDE };
        let sign = if self.delay > r.far || ratio < 1.0 { -1.0 } else { 1.0 };
        // Quanto dá para pular sem sair da faixa.
        let room = if sign < 0.0 { self.delay - r.near } else { r.far - self.delay };
        if room < MIN_JUMP as f64 {
            return;
        }
        let used = room / (r.far - r.near);
        let must = used > 0.9;
        let mut max = r.jump.min(room as usize);
        if !must {
            // Nem o trecho pulado (ou repetido) nem a emenda podem conter um ataque.
            let margin = (FADE + BLOCK) as f64;
            let clear = |j: usize| if sign < 0.0 { !self.attacked(self.delay, self.delay - j as f64 - margin) } else { !self.attacked(self.delay + j as f64, self.delay - margin) };
            while !clear(max) {
                if max < MIN_JUMP + BLOCK {
                    return;
                }
                max -= BLOCK;
            }
        }
        let (j, like) = self.best_jump(sign, max);
        if must || like > 0.98 - 0.7 * used * used {
            self.old = Some((self.delay, FADE, like.max(0.0)));
            self.delay += sign * j as f64;
        }
    }

    pub fn run(&mut self, x: [f64; 2], ratio: f64) -> [f64; 2] {
        self.write(x);
        // A leitura anda `ratio` amostras enquanto a escrita anda 1.
        self.delay += 1.0 - ratio;
        let off = ratio != 1.0 || self.delay > WIDE.far;
        if off && self.old.is_none() && self.written > SIZE && self.written % CHECK == 0 {
            self.look(ratio);
        }
        let y = self.read(self.delay);
        let Some((d, left, like)) = self.old else { return y };
        let d = d + 1.0 - ratio;
        let z = self.read(d);
        self.old = (left > 1).then_some((d, left - 1, like));
        let t = left as f64 / FADE as f64;
        // Trechos pouco parecidos perdem volume no meio da emenda: compensa.
        let g = 1.0 / ((1.0 - t).powi(2) + t * t + 2.0 * like * t * (1.0 - t)).sqrt();
        [0, 1].map(|c| (y[c] + (z[c] - y[c]) * t) * g)
    }
}
