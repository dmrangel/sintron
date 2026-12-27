//! Efeitos que o CamillaDSP não faz (saturação, restauradores, auto-gain, órbita, tom) e os espaciais e
//! de timbre que combinam com eles. Rodam antes do CamillaDSP (stage.rs), só quando algum está em uso.
//! Mesma lista de efeitos do Vértice (github.com/skoolag3/VerticePlayerPC), com implementação própria.
//!
//! Ordem: tom → auto-gain → espaço → timbre → ambiência → restauradores → saturação → filtro de DAC.
//! No fim, o limiter (limit.rs) segura os picos sem cortar a onda; o do CamillaDSP é a última garantia.

mod blocks;
pub mod limit;
mod pitch;
pub mod stage;

use super::spatial::{race_gain, Ambiophonics};
use blocks::*;
use pitch::Pitch;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    #[default]
    Off,
    Wide,
    Room,
    Orbit,
    Surround,
    Theater,
    Holographic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Saturation {
    #[default]
    Off,
    Triode,
    Tape,
    Transformer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dac {
    #[default]
    Linear,
    Minimum,
    Nos,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub space: Space,
    /// 0–100.
    pub space_amount: f64,
    /// 0 = mono, 100 = normal, 200 = o dobro das laterais.
    pub width: f64,
    pub bass_db: f64,
    pub treble_db: f64,
    /// 0–100.
    pub clarity: f64,
    pub exciter: bool,
    pub pultec: bool,
    /// 0–100.
    pub reverb: f64,
    pub saturation: Saturation,
    pub dac: Dac,
    pub air: bool,
    pub dynamics: bool,
    pub auto_gain: bool,
    /// Tom em semitons, sem mudar a velocidade.
    pub semitones: f64,
    pub a432: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            space: Space::Off,
            space_amount: 80.0,
            width: 100.0,
            bass_db: 0.0,
            treble_db: 0.0,
            clarity: 0.0,
            exciter: false,
            pultec: false,
            reverb: 0.0,
            saturation: Saturation::Off,
            dac: Dac::Linear,
            air: false,
            dynamics: false,
            auto_gain: false,
            semitones: 0.0,
            a432: false,
        }
    }
}

impl Effects {
    /// Algum efeito muda o som?
    pub fn active(&self) -> bool {
        // A intensidade sozinha não faz nada.
        let idle = Effects { space_amount: self.space_amount, ..Effects::default() };
        *self != idle && !(self.space != Space::Off && self.space_amount <= 0.0 && Effects { space: Space::Off, ..self.clone() } == idle)
    }

    fn ratio(&self) -> f64 {
        2f64.powf(self.semitones.clamp(-12.0, 12.0) / 12.0) * if self.a432 { 432.0 / 440.0 } else { 1.0 }
    }
}

/// Quanto cada modo usa de cada ingrediente, na intensidade máxima.
struct Recipe {
    /// Ganho das laterais acima de 120 Hz.
    side: f64,
    /// O canal oposto, atrasado e abafado (sombra da cabeça).
    cross: f64,
    /// Primeiras reflexões da sala.
    early: f64,
    /// Laterais espalhadas no tempo, com o realce da orelha.
    diffuse: f64,
    sub: f64,
    orbit: bool,
    /// Deixa a música no mesmo volume com e sem o efeito (teste efeito_espacial_nao_muda_o_volume).
    trim_db: f64,
}

fn recipe(s: Space) -> Recipe {
    let r = |side, cross, early, diffuse, sub, trim_db| Recipe { side, cross, early, diffuse, sub, orbit: s == Space::Orbit, trim_db };
    match s {
        Space::Off => r(1.0, 0.0, 0.0, 0.0, 1.0, 0.0),
        Space::Wide => r(1.8, 0.0, 0.0, 0.22, 1.0, -0.7),
        Space::Room => r(1.25, 0.16, 0.38, 0.18, 1.0, 0.2),
        Space::Orbit => r(1.35, 0.0, 0.28, 0.28, 1.0, 3.1),
        Space::Surround => r(1.55, 0.1, 0.45, 0.45, 1.0, -0.2),
        Space::Theater => r(1.6, 0.0, 0.5, 0.3, 1.3, -0.7),
        Space::Holographic => r(1.45, 0.16, 0.35, 0.55, 1.1, 0.0),
    }
}

/// Atrasos (ms) das reflexões que chegam a cada ouvido, sem múltiplos comuns, e o ganho de cada uma.
const EARLY: [[(f64, f64); 3]; 2] = [[(7.9, 0.6), (17.3, 0.42), (29.1, 0.28)], [(11.3, 0.6), (21.7, 0.42), (34.7, 0.28)]];

struct Spatial {
    mode: Space,
    wet: Smooth,
    bass_side: Lp,
    bass_mid: Lp,
    room: [Delay; 2],
    walls: [Lp; 2],
    head: [Delay; 2],
    shadow: [Lp; 2],
    spread: [[Diffuse; 2]; 2],
    ear: [[Bq; 2]; 2],
    far: [Lp; 2],
    phase: f64,
    fs: f64,
}

impl Spatial {
    fn new(fs: f64) -> Self {
        let two = |f: &dyn Fn(usize) -> Lp| [f(0), f(1)];
        Self {
            mode: Space::Off,
            wet: Smooth::new(0.0, fs),
            bass_side: Lp::new(120.0, fs),
            bass_mid: Lp::new(90.0, fs),
            room: [Delay::ms(40.0, fs), Delay::ms(40.0, fs)],
            walls: two(&|_| Lp::new(4200.0, fs)),
            head: [Delay::ms(0.27, fs), Delay::ms(0.27, fs)],
            shadow: two(&|_| Lp::new(700.0, fs)),
            // Tempos diferentes em cada ouvido: é a diferença que dá a sensação de largura.
            spread: [[Diffuse::new(1.9, 0.6, fs), Diffuse::new(4.3, -0.5, fs)], [Diffuse::new(2.6, 0.6, fs), Diffuse::new(5.1, -0.5, fs)]],
            ear: [3100.0, 3300.0].map(|f| [Bq::new(Kind::Peak(3.0), f, 1.6, fs), Bq::new(Kind::Peak(-4.5), f * 2.4, 3.0, fs)]),
            far: two(&|_| Lp::new(2500.0, fs)),
            phase: 0.0,
            fs,
        }
    }

    fn run(&mut self, x: [f64; 2], fx: &Effects) -> [f64; 2] {
        // Troca de modo: o efeito some, muda e volta.
        let switching = fx.space != self.mode;
        let wet = self.wet.to(if switching || fx.space == Space::Off { 0.0 } else { (fx.space_amount / 100.0).clamp(0.0, 1.0) });
        if switching && wet < 0.002 {
            self.mode = fx.space;
        }
        if self.mode == Space::Off {
            return x;
        }
        let r = recipe(self.mode);
        let (mid, side) = ((x[0] + x[1]) / 2.0, (x[0] - x[1]) / 2.0);
        let low_side = self.bass_side.run(side);
        let low_mid = self.bass_mid.run(mid);
        let high_side = side - low_side;
        // Os graves ficam fora da sala e do espalhamento: ali só embolariam.
        let send = 0.4 * (mid - low_mid);
        let center = mid + (r.sub - 1.0) * low_mid;
        let mut out = [0.0; 2];
        for ch in 0..2 {
            let sign = if ch == 0 { 1.0 } else { -1.0 };
            self.room[ch].push(send + sign * 0.8 * high_side);
            let echo: f64 = EARLY[ch].iter().map(|(ms, g)| g * self.room[ch].tap((ms * self.fs / 1000.0) as usize)).sum();
            let [a, b] = &mut self.spread[ch];
            let diffuse = b.run(a.run(sign * high_side));
            let [peak, notch] = &mut self.ear[ch];
            let cross = self.shadow[ch].run(self.head[ch].run(x[1 - ch]));
            out[ch] = center + sign * (low_side + r.side * high_side)
                + r.cross * (cross - 0.5 * center)
                + r.early * self.walls[ch].run(echo)
                + r.diffuse * notch.run(peak.run(diffuse));
        }
        if r.orbit {
            // Uma volta a cada 8 s: o lado que se afasta perde volume e agudos.
            self.phase = (self.phase + 2.0 * PI / (8.0 * self.fs)) % (2.0 * PI);
            let pan = self.phase.sin();
            for ch in 0..2 {
                let away = (if ch == 0 { pan } else { -pan } + 1.0) / 2.0;
                let dull = self.far[ch].run(out[ch]);
                out[ch] = (out[ch] + 0.7 * away * (dull - out[ch])) * (1.0 - 0.6 * away);
            }
        }
        let g = db(r.trim_db);
        [0, 1].map(|ch| x[ch] + wet * (out[ch] * g - x[ch]))
    }
}

/// Ambiophonic R.A.C.E. (Glasgal & Miller, 2007): Lo = L − a·BP·z^−d·Ro e o mesmo para Ro, recursivo.
struct Race {
    set: Ambiophonics,
    wet: Smooth,
    gain: f64,
    band: [[Bq; 2]; 2],
    last: [Delay; 2],
    fs: f64,
}

impl Race {
    fn new(fs: f64) -> Self {
        let mut r = Self { set: Ambiophonics::default(), wet: Smooth::new(0.0, fs), gain: 1.0, band: Default::default(), last: [Delay::ms(0.0, fs), Delay::ms(0.0, fs)], fs };
        r.tune(&Ambiophonics::default());
        r
    }

    fn tune(&mut self, a: &Ambiophonics) {
        let q = std::f64::consts::FRAC_1_SQRT_2;
        self.gain = db(race_gain(a, self.fs));
        self.band = std::array::from_fn(|_| [Bq::new(Kind::High, a.low_hz, q, self.fs), Bq::new(Kind::Low, a.high_hz, q, self.fs)]);
        self.last = std::array::from_fn(|_| Delay::ms(a.delay_us / 1000.0, self.fs));
        self.set = a.clone();
    }

    fn run(&mut self, x: [f64; 2], a: &Ambiophonics) -> [f64; 2] {
        // Ajuste novo: some, refaz e volta.
        let same = Ambiophonics { enabled: self.set.enabled, ..a.clone() } == self.set;
        let wet = self.wet.to(if a.enabled && same { 1.0 } else { 0.0 });
        if !same && wet < 0.002 {
            self.tune(a);
        }
        if wet == 0.0 {
            return x;
        }
        let g = db(-self.set.attenuation_db);
        let y = [0, 1].map(|ch| {
            let [hp, lp] = &mut self.band[ch];
            x[ch] - g * lp.run(hp.run(self.last[1 - ch].out()))
        });
        self.last[0].push(y[0]);
        self.last[1].push(y[1]);
        [0, 1].map(|ch| x[ch] + wet * (y[ch] * self.gain - x[ch]))
    }
}

struct Tone {
    width: Smooth,
    bass_side: Lp,
    shelves: [[Bq; 2]; 2],
    bass_db: Smooth,
    treble_db: Smooth,
    tuned: (f64, f64),
    /// Os filtros são refeitos a cada 16 amostras enquanto o ganho anda.
    tick: u8,
    pultec: [[Bq; 2]; 2],
    pultec_mix: Smooth,
    clarity: Smooth,
    presence: [Bq; 2],
    hit: [(Env, Env); 2],
    exciter: Smooth,
    bass: [Bq; 2],
    harmonics: [[Bq; 2]; 2],
    fs: f64,
}

impl Tone {
    fn new(fs: f64) -> Self {
        let bq = |k: fn(f64) -> Kind, g, f, q| Bq::new(k(g), f, q, fs);
        Self {
            width: Smooth::new(1.0, fs),
            bass_side: Lp::new(120.0, fs),
            shelves: std::array::from_fn(|_| [bq(Kind::LowShelf, 0.0, 120.0, 0.7), bq(Kind::HighShelf, 0.0, 6000.0, 0.7)]),
            bass_db: Smooth::new(0.0, fs),
            treble_db: Smooth::new(0.0, fs),
            tuned: (0.0, 0.0),
            tick: 0,
            // O truque do Pultec: reforça o fundo e corta logo acima, então o grave cresce sem embolar.
            pultec: std::array::from_fn(|_| [bq(Kind::LowShelf, 5.0, 60.0, 0.8), bq(Kind::Peak, -3.5, 210.0, 0.8)]),
            pultec_mix: Smooth::new(0.0, fs),
            clarity: Smooth::new(0.0, fs),
            presence: std::array::from_fn(|_| Bq::new(Kind::High, 3000.0, 0.7, fs)),
            hit: std::array::from_fn(|_| (Env::new(0.001, 0.03, fs), Env::new(0.03, 0.12, fs))),
            exciter: Smooth::new(0.0, fs),
            bass: std::array::from_fn(|_| Bq::new(Kind::Low, 110.0, 0.7, fs)),
            harmonics: std::array::from_fn(|_| [Bq::new(Kind::High, 70.0, 0.7, fs), Bq::new(Kind::Low, 420.0, 0.7, fs)]),
            fs,
        }
    }

    fn run(&mut self, x: [f64; 2], fx: &Effects) -> [f64; 2] {
        let gains = (self.bass_db.to(fx.bass_db.clamp(-12.0, 12.0)), self.treble_db.to(fx.treble_db.clamp(-12.0, 12.0)));
        self.tick = (self.tick + 1) % 16;
        if self.tick == 0 && self.tuned != gains {
            self.tuned = gains;
            for [low, high] in &mut self.shelves {
                low.tune(Kind::LowShelf(gains.0), 120.0, 0.7, self.fs);
                high.tune(Kind::HighShelf(gains.1), 6000.0, 0.7, self.fs);
            }
        }
        let width = self.width.to((fx.width / 100.0).clamp(0.0, 2.0));
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let pultec = self.pultec_mix.to(on(fx.pultec));
        let clarity = self.clarity.to((fx.clarity / 100.0).clamp(0.0, 1.0));
        let exciter = self.exciter.to(on(fx.exciter));

        let (mid, side) = ((x[0] + x[1]) / 2.0, (x[0] - x[1]) / 2.0);
        // Alargar só acima dos graves: grave largo perde força em caixas.
        let low = self.bass_side.run(side);
        let side = low * width.min(1.0) + (side - low) * width;
        let mut y = [mid + side, mid - side];
        for (ch, y) in y.iter_mut().enumerate() {
            let [a, b] = &mut self.shelves[ch];
            *y = b.run(a.run(*y));
            let [a, b] = &mut self.pultec[ch];
            let p = b.run(a.run(*y));
            *y += pultec * (p - *y);
            // Harmônicos dos graves: a caixinha que não toca 50 Hz toca 100 e 150, e o ouvido completa.
            let b = 1.6 * self.bass[ch].run(*y);
            let [hp, lp] = &mut self.harmonics[ch];
            let h = lp.run(hp.run(0.35 * b * b.abs() + 0.3 * (b.tanh() - b)));
            // Clareza: presença, um pouco de harmônico e mais ênfase no ataque das notas.
            let p = self.presence[ch].run(*y);
            let (fast, slow) = &mut self.hit[ch];
            let hit = (fast.run(p.abs()) - slow.run(p.abs())).max(0.0);
            *y += exciter * h + clarity * (0.3 * p + 0.08 * (p * 2.5).tanh() + 1.2 * hit.min(0.4) * p);
        }
        y
    }
}

/// Ambiência: quatro linhas de atraso realimentadas por uma matriz de Hadamard.
struct Reverb {
    mix: Smooth,
    pre: [Delay; 2],
    cut: [Bq; 2],
    spread: [[Diffuse; 2]; 2],
    lines: [Delay; 4],
    damp: [Lp; 4],
}

impl Reverb {
    fn new(fs: f64) -> Self {
        Self {
            mix: Smooth::new(0.0, fs),
            pre: [Delay::ms(20.0, fs), Delay::ms(20.0, fs)],
            cut: std::array::from_fn(|_| Bq::new(Kind::High, 150.0, 0.7, fs)),
            spread: [[Diffuse::new(4.9, 0.6, fs), Diffuse::new(8.3, 0.6, fs)], [Diffuse::new(5.7, 0.6, fs), Diffuse::new(9.1, 0.6, fs)]],
            lines: [33.7, 41.3, 49.9, 61.1].map(|ms| Delay::ms(ms, fs)),
            damp: std::array::from_fn(|_| Lp::new(4500.0, fs)),
        }
    }

    fn run(&mut self, x: [f64; 2], fx: &Effects) -> [f64; 2] {
        let mix = self.mix.to((fx.reverb / 100.0).clamp(0.0, 1.0));
        if mix == 0.0 {
            return x;
        }
        let sent = [0, 1].map(|ch| {
            let v = self.cut[ch].run(self.pre[ch].run(x[ch]));
            let [a, b] = &mut self.spread[ch];
            b.run(a.run(v))
        });
        let d: [f64; 4] = std::array::from_fn(|i| self.lines[i].out());
        let f: [f64; 4] = std::array::from_fn(|i| self.damp[i].run(d[i]));
        // A matriz conserva a energia; quem apaga a cauda é o fator (mais intensidade, cauda mais longa).
        let k = 0.5 * (0.7 + 0.16 * mix);
        let (a, b, c, e) = (f[0] + f[1], f[0] - f[1], f[2] + f[3], f[2] - f[3]);
        let back = [a + c, b + e, a - c, b - e];
        for i in 0..4 {
            self.lines[i].push(0.35 * sent[i % 2] + k * back[i]);
        }
        [x[0] + mix * 0.75 * (d[0] + 0.7 * d[2]), x[1] + mix * 0.75 * (d[1] + 0.7 * d[3])]
    }
}

struct Restore {
    air: Smooth,
    band: [[Bq; 2]; 2],
    top: [Bq; 2],
    dynamics: Smooth,
    fast: Env,
    slow: Env,
}

impl Restore {
    fn new(fs: f64) -> Self {
        Self {
            air: Smooth::new(0.0, fs),
            // Só até 11 kHz: o dobro disso ainda cabe em 48 kHz, sem virar ruído.
            band: std::array::from_fn(|_| [Bq::new(Kind::High, 6500.0, 0.7, fs), Bq::new(Kind::Low, 11000.0, 0.7, fs)]),
            top: std::array::from_fn(|_| Bq::new(Kind::High, 12500.0, 0.7, fs)),
            dynamics: Smooth::new(0.0, fs),
            fast: Env::new(0.0008, 0.02, fs),
            slow: Env::new(0.04, 0.15, fs),
        }
    }

    fn run(&mut self, mut x: [f64; 2], fx: &Effects) -> [f64; 2] {
        let air = self.air.to(if fx.air { 1.0 } else { 0.0 });
        let dynamics = self.dynamics.to(if fx.dynamics { 1.0 } else { 0.0 });
        if air > 0.0 {
            for (ch, y) in x.iter_mut().enumerate() {
                let [hp, lp] = &mut self.band[ch];
                let b = lp.run(hp.run(*y));
                // Retificar dobra a frequência; a raiz do nível mantém o brilho proporcional à música.
                *y += air * 0.9 * self.top[ch].run(b.abs());
            }
        }
        // Devolve ataque a gravação comprimida: até +3 dB nos primeiros milissegundos da nota.
        let peak = x[0].abs().max(x[1].abs());
        let (f, s) = (self.fast.run(peak), self.slow.run(peak));
        let lift = 1.0 + dynamics * ((f - s) / (s + 0.05)).clamp(0.0, 1.0) * 0.41;
        x.map(|y| y * lift)
    }
}

/// Curva de saturação com ganho 1 em sinal fraco: só o que é alto muda.
fn curve(x: f64, drive: f64, bias: f64) -> f64 {
    let t = bias.tanh();
    ((drive * x + bias).tanh() - t) / (drive * (1.0 - t * t))
}

struct Color {
    mix: Smooth,
    mode: Saturation,
    head: [Lp; 2],
    iron: [Lp; 2],
    dc: [Lp; 2],
    dac: Dac,
    dac_mix: Smooth,
    phase: [Bq; 2],
    roll: [Bq; 2],
    /// Reforço de graves e agudos que chega aqui.
    pushed: Smooth,
}

impl Color {
    fn new(fs: f64) -> Self {
        Self {
            mix: Smooth::new(0.0, fs),
            mode: Saturation::Off,
            head: std::array::from_fn(|_| Lp::new(15000.0, fs)),
            iron: std::array::from_fn(|_| Lp::new(130.0, fs)),
            dc: std::array::from_fn(|_| Lp::new(5.0, fs)),
            dac: Dac::Linear,
            dac_mix: Smooth::new(0.0, fs),
            pushed: Smooth::new(1.0, fs),
            phase: std::array::from_fn(|_| Bq::new(Kind::All, 16000.0, 0.8, fs)),
            // Conversor sem oversampling: os agudos caem ~3 dB no fim da faixa.
            roll: std::array::from_fn(|_| Bq::new(Kind::HighShelf(-3.0), 14000.0, 0.7, fs)),
        }
    }

    fn run(&mut self, x: [f64; 2], fx: &Effects) -> [f64; 2] {
        let switching = fx.saturation != self.mode;
        let mix = self.mix.to(if switching || fx.saturation == Saturation::Off { 0.0 } else { 1.0 });
        if switching && mix < 0.002 {
            self.mode = fx.saturation;
        }
        let dac_switching = fx.dac != self.dac;
        let dac = self.dac_mix.to(if dac_switching || fx.dac == Dac::Linear { 0.0 } else { 1.0 });
        if dac_switching && dac < 0.002 {
            self.dac = fx.dac;
        }
        // Reforçar os graves não pode virar distorção: a saturação enxerga o nível de antes do reforço.
        let pushed = self.pushed.to(db(fx.bass_db.max(fx.treble_db).max(if fx.pultec { 5.0 } else { 0.0 }).clamp(0.0, 12.0)));
        [0, 1].map(|ch| {
            let input = x[ch];
            let x = input / pushed;
            let y = match self.mode {
                Saturation::Off => x,
                // Válvula: curva torta, que cria harmônicos pares (o "quente").
                Saturation::Triode => curve(x, 0.9, 0.35),
                // Fita: dos dois lados igual, com os agudos arredondados pela cabeça.
                Saturation::Tape => curve(0.3 * x + 0.7 * self.head[ch].run(x), 1.1, 0.0),
                // Transformador: só os graves saturam o núcleo.
                Saturation::Transformer => {
                    let low = self.iron[ch].run(x);
                    (x - low) + curve(low, 1.8, 0.15) * 1.08
                }
            };
            // A curva torta desloca o centro da onda; tira o que sobrar de corrente contínua.
            let y = input + mix * ((y - self.dc[ch].run(y)) * pushed - input);
            let z = match self.dac {
                Dac::Linear => y,
                Dac::Minimum => self.phase[ch].run(y),
                Dac::Nos => self.roll[ch].run(y),
            };
            y + dac * (z - y)
        })
    }
}

/// Nivela o volume entre músicas: mede devagar (3 s) e corrige devagar, para não "respirar" no meio da faixa.
struct AutoGain {
    weight: [Bq; 2],
    level: Lp,
    gain: Lp,
    heard: bool,
}

/// Potência média alvo (~ -16 dBFS) e o quanto o ganho pode andar para cada lado.
const TARGET: f64 = 0.025;
const RANGE_DB: f64 = 6.0;

impl AutoGain {
    fn new(fs: f64) -> Self {
        let mut gain = Lp::time(1.5, fs);
        gain.set(1.0);
        let mut level = Lp::time(3.0, fs);
        level.set(TARGET);
        // Sem os graves, que pesam na medida e pouco no ouvido.
        Self { weight: std::array::from_fn(|_| Bq::new(Kind::High, 80.0, 0.7, fs)), level, gain, heard: false }
    }

    fn run(&mut self, x: [f64; 2], fx: &Effects) -> [f64; 2] {
        if !fx.auto_gain {
            if !self.heard {
                return x;
            }
            let g = self.gain.run(1.0);
            self.heard = (g - 1.0).abs() > 1e-4;
            return x.map(|v| v * g);
        }
        self.heard = true;
        let p = (0..2).map(|ch| self.weight[ch].run(x[ch]).powi(2)).sum::<f64>() / 2.0;
        // Silêncio e fim de faixa não contam: senão a próxima música começaria alta demais.
        let wanted = if p > 1e-6 { self.level.run(p) } else { self.level.run(self.level.clone().run(TARGET)) };
        let g = self.gain.run((TARGET / wanted.max(1e-6)).sqrt().clamp(db(-RANGE_DB), db(RANGE_DB)));
        x.map(|v| v * g)
    }
}

pub struct Chain {
    pitch: Pitch,
    tuned: Smooth,
    gain: AutoGain,
    space: Spatial,
    race: Race,
    tone: Tone,
    reverb: Reverb,
    restore: Restore,
    color: Color,
}

impl Chain {
    pub fn new(fs: f64) -> Self {
        Self {
            pitch: Pitch::new(),
            tuned: Smooth::new(0.0, fs),
            gain: AutoGain::new(fs),
            space: Spatial::new(fs),
            race: Race::new(fs),
            tone: Tone::new(fs),
            reverb: Reverb::new(fs),
            restore: Restore::new(fs),
            color: Color::new(fs),
        }
    }

    pub fn run(&mut self, x: [f64; 2], fx: &Effects, race: &Ambiophonics) -> [f64; 2] {
        let ratio = fx.ratio();
        let tuned = self.tuned.to(if ratio == 1.0 { 0.0 } else { 1.0 });
        let p = self.pitch.run(x, ratio);
        let mut y = [0, 1].map(|ch| x[ch] + tuned * (p[ch] - x[ch]));
        y = self.gain.run(y, fx);
        y = self.space.run(y, fx);
        y = self.race.run(y, race);
        y = self.tone.run(y, fx);
        y = self.reverb.run(y, fx);
        y = self.restore.run(y, fx);
        self.color.run(y, fx)
    }
}

#[cfg(test)]
mod tests;
