//! Limiter com antecipação: olha 2 ms à frente e baixa o volume antes do pico, sem cortar a onda.
//! Fica no fim dos efeitos, mas mede o que vai sair no fim de tudo (Meter): o som já com o equalizador e o
//! volume que o CamillaDSP aplica depois. Em volume baixo há folga e ele não age.

use super::blocks::{db, Bq, Kind};
use crate::dsp::preset::{Band, EqTarget, FilterType};

use std::collections::VecDeque;

const AHEAD: usize = 96;
const CEILING: f64 = 0.985;

/// O que o CamillaDSP faz com o som depois daqui.
#[derive(Debug, Clone, PartialEq)]
pub struct After {
    /// Limiter ligado no preset.
    pub limit: bool,
    /// Volume do app.
    pub gain_db: f64,
    pub preamp_db: f64,
    /// Correção do fone, proteção e loudness (sempre nos dois canais).
    pub correction: Vec<Band>,
    pub eq: Vec<Band>,
    pub target: EqTarget,
}

impl Default for After {
    fn default() -> Self {
        Self { limit: true, gain_db: 0.0, preamp_db: 0.0, correction: vec![], eq: vec![], target: EqTarget::Stereo }
    }
}

fn filters(bands: &[Band], fs: f64) -> Vec<[Bq; 2]> {
    let kind = |b: &Band| match b.kind {
        FilterType::Peaking => Kind::Peak(b.gain_db),
        FilterType::Lowshelf => Kind::LowShelf(b.gain_db),
        FilterType::Highshelf => Kind::HighShelf(b.gain_db),
        FilterType::Lowpass => Kind::Low,
        FilterType::Highpass => Kind::High,
        FilterType::Notch => Kind::Notch,
        FilterType::Bandpass => Kind::Band,
        FilterType::Allpass => Kind::All,
    };
    bands.iter().filter(|b| b.enabled).map(|b| [Bq::new(kind(b), b.freq, b.q, fs), Bq::new(kind(b), b.freq, b.q, fs)]).collect()
}

/// Passa uma cópia do som pelos mesmos filtros do CamillaDSP e devolve o pico que sairia.
pub struct Meter {
    after: After,
    gain: f64,
    correction: Vec<[Bq; 2]>,
    eq: Vec<[Bq; 2]>,
    fs: f64,
}

impl Meter {
    pub fn new(fs: f64) -> Self {
        Self { after: After::default(), gain: 1.0, correction: vec![], eq: vec![], fs }
    }

    /// true = mudou.
    pub fn set(&mut self, after: &After) -> bool {
        if self.after == *after {
            return false;
        }
        // Mudar só o volume não refaz os filtros.
        if self.after.correction != after.correction {
            self.correction = filters(&after.correction, self.fs);
        }
        if self.after.eq != after.eq {
            self.eq = filters(&after.eq, self.fs);
        }
        self.gain = db(after.gain_db + after.preamp_db);
        self.after = after.clone();
        true
    }

    pub fn peak(&mut self, x: [f64; 2]) -> f64 {
        if !self.after.limit {
            return 0.0;
        }
        let run = |f: &mut Vec<[Bq; 2]>, x: [f64; 2], on: [bool; 2]| {
            f.iter_mut().fold(x, |x, f| [0, 1].map(|ch| if on[ch] { f[ch].run(x[ch]) } else { x[ch] }))
        };
        let mut y = run(&mut self.correction, x, [true; 2]);
        if self.after.target == EqTarget::Stereo {
            y = run(&mut self.eq, y, [true; 2]);
        } else {
            let mid = self.after.target == EqTarget::Mid;
            let [m, s] = run(&mut self.eq, [(y[0] + y[1]) / 2.0, (y[0] - y[1]) / 2.0], [mid, !mid]);
            y = [m + s, m - s];
        }
        y[0].abs().max(y[1].abs()) * self.gain
    }
}

pub struct Limit {
    line: VecDeque<[f64; 2]>,
    /// Menor ganho pedido na janela, em ordem crescente (posição, ganho).
    lowest: VecDeque<(u64, f64)>,
    /// Média da janela: transforma o degrau em rampa.
    ramp: VecDeque<f64>,
    sum: f64,
    release: f64,
    held: f64,
    n: u64,
    /// Folga aprendida: o equalizador ainda "lembra" do grave de antes da redução e passa um pouco do teto.
    trim: f64,
    /// A folga em uso quando o que sai agora foi calculado.
    used: VecDeque<f64>,
    recover: f64,
    /// Amostras sem aprender depois de um ajuste: o que sai ainda é do ajuste anterior.
    wait: u32,
    settle: u32,
    /// Volume de base: numa música que passa do teto toda hora, abaixa tudo devagar e por igual, em vez de
    /// deixar a música inteira afundar e voltar a cada batida.
    base: f64,
    down: f64,
    up: f64,
    /// Depois de mudar o volume ou o equalizador, a base antiga some logo.
    fresh: u32,
}

impl Limit {
    pub fn new(fs: f64) -> Self {
        Self {
            line: VecDeque::from(vec![[0.0; 2]; AHEAD]),
            lowest: VecDeque::new(),
            ramp: VecDeque::from(vec![1.0; AHEAD]),
            sum: AHEAD as f64,
            release: 1.0 - (-1.0 / (0.08 * fs)).exp(),
            held: 1.0,
            n: 0,
            trim: 1.0,
            used: VecDeque::from(vec![1.0; 2 * AHEAD]),
            recover: 1.0 - (-1.0 / (20.0 * fs)).exp(),
            wait: 0,
            settle: (0.1 * fs) as u32,
            base: 1.0,
            down: 1.0 - (-1.0 / (0.15 * fs)).exp(),
            up: 1.0 - (-1.0 / (15.0 * fs)).exp(),
            fresh: 0,
        }
    }

    /// `peak`: quanto esta amostra vai dar no fim (Meter::peak).
    pub fn run(&mut self, x: [f64; 2], peak: f64) -> [f64; 2] {
        let (x, peak) = (x.map(|v| v * self.base), peak * self.base);
        let top = CEILING * self.trim;
        let need = if peak > top { top / peak } else { 1.0 };
        while self.lowest.back().is_some_and(|b| b.1 >= need) {
            self.lowest.pop_back();
        }
        self.lowest.push_back((self.n, need));
        while self.lowest[0].0 + (AHEAD as u64) < self.n {
            self.lowest.pop_front();
        }
        self.n += 1;
        self.held = self.lowest[0].1.min(self.held + self.release * (1.0 - self.held));
        if self.held > 0.999_999 {
            self.held = 1.0;
        }
        // Até 1 dB fica por conta da redução rápida, que nesse tamanho não se ouve: o som não abaixa mais que o preciso.
        self.base += if self.held < 0.999 {
            self.down * self.base * (self.held / 0.89 - 1.0).min(0.0)
        } else if self.fresh > 0 {
            30.0 * self.up * (1.0 - self.base)
        } else {
            self.up * (1.0 - self.base)
        };
        if self.base > 0.999_999 {
            self.base = 1.0;
        }
        self.fresh = self.fresh.saturating_sub(1);
        self.ramp.push_back(self.held);
        self.sum += self.held - self.ramp.pop_front().unwrap();
        self.line.push_back(x);
        let g = (self.sum / AHEAD as f64).min(1.0);
        self.line.pop_front().unwrap().map(|v| v * g)
    }

    /// O volume ou o equalizador mudou: esquece a folga.
    pub fn reset(&mut self) {
        self.trim = 1.0;
        self.used.iter_mut().for_each(|t| *t = 1.0);
        self.wait = self.settle;
        self.fresh = 20 * self.settle;
    }

    /// `out`: o pico que saiu de fato no fim de tudo.
    pub fn check(&mut self, out: f64) {
        if self.wait > 0 {
            self.wait -= 1;
        } else if out > CEILING {
            self.trim = self.trim.min(self.used[0] * 0.973 * CEILING / out).max(0.6);
        } else {
            self.trim += self.recover * (1.0 - self.trim);
        }
        self.used.pop_front();
        self.used.push_back(self.trim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segura_o_pico_e_nao_toca_no_resto() {
        let mut l = Limit::new(48000.0);
        let mut run = |x: [f64; 2]| l.run(x, x[0].abs().max(x[1].abs()));
        let wave = |n: usize, a: f64| [a * (n as f64 * 0.05).sin(), a * (n as f64 * 0.031).cos()];
        for n in 0..5000 {
            let y = run(wave(n, 0.9));
            if n >= AHEAD {
                assert!((y[0] - wave(n - AHEAD, 0.9)[0]).abs() < 1e-9, "abaixo do teto só atrasa");
            }
        }
        for n in 5000..60000 {
            let y = run(wave(n, if n % 9000 < 3000 { 4.0 } else { 0.5 }));
            assert!(y[0].abs() <= CEILING + 1e-6 && y[1].abs() <= CEILING + 1e-6, "passou do teto: {y:?}");
        }
    }

    /// 23/12/2026: reforçar o equalizador fazia o CamillaDSP cortar a onda no limite (distorção).
    #[test]
    fn equalizador_reforcado_nao_corta_a_onda() {
        let fs = 48000.0;
        // Devolve o maior pico depois do 1º segundo (a primeira batida ensina a folga) e a energia enviada.
        let run = |after: &After, tone: f64, beat: bool| {
            let (mut m, mut real, mut l) = (Meter::new(fs), Meter::new(fs), Limit::new(fs));
            m.set(after);
            real.set(after);
            // O que o CamillaDSP faria depois.
            let mut eq = filters(&after.eq, fs);
            let (mut worst, mut power) = (0.0f64, 0.0);
            for n in 0..192000 {
                let t = n as f64 / fs * 2.0 * std::f64::consts::PI;
                let on = if beat && (n / 12000) % 2 == 1 { 0.1 } else { 1.0 };
                let x = [on * (0.6 * (tone * t).sin() + 0.35 * (900.0 * t).sin()); 2];
                let y = l.run(x, m.peak(x));
                l.check(real.peak(y));
                let out = eq.iter_mut().fold(y[0], |v, f| f[0].run(v)) * db(after.gain_db);
                if n > 48000 {
                    worst = worst.max(out.abs());
                    power += y[0] * y[0];
                }
            }
            (worst, power)
        };
        let eq = |freq, gain_db| After { eq: vec![Band { kind: FilterType::Lowshelf, freq, gain_db, q: 0.7, enabled: true }], ..After::default() };
        // O CamillaDSP corta em -0,1 dB.
        for (freq, gain) in [(100.0, 6.0), (100.0, 9.0), (60.0, 12.0), (100.0, 16.0)] {
            for tone in [30.0, 50.0, 90.0] {
                for beat in [false, true] {
                    let peak = run(&eq(freq, gain), tone, beat).0;
                    assert!(peak < db(-0.1), "{freq} Hz {gain:+} dB, tom {tone}, batida {beat}: {:+.2} dB", 20.0 * peak.log10());
                }
            }
        }
        // Com o volume a -20 dB há folga: nada é reduzido.
        let low = |a: After| After { gain_db: -20.0, ..a };
        let flat = run(&low(After::default()), 50.0, false).1;
        assert!((run(&low(eq(100.0, 9.0)), 50.0, false).1 / flat - 1.0).abs() < 1e-6);
        // Limiter desligado pelo usuário: não age.
        assert!(run(&After { limit: false, ..eq(100.0, 9.0) }, 50.0, false).0 > 1.3);
    }
}
