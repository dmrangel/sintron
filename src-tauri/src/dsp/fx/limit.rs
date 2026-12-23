//! Limiter com antecipação: olha 2 ms à frente e baixa o volume antes do pico, sem cortar a onda.
//! Fica no fim dos efeitos; o limiter do CamillaDSP continua protegendo o que o equalizador somar depois.

use std::collections::VecDeque;

const AHEAD: usize = 96;
const CEILING: f64 = 0.985;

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
        }
    }

    pub fn run(&mut self, x: [f64; 2]) -> [f64; 2] {
        let peak = x[0].abs().max(x[1].abs());
        let need = if peak > CEILING { CEILING / peak } else { 1.0 };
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
        self.ramp.push_back(self.held);
        self.sum += self.held - self.ramp.pop_front().unwrap();
        self.line.push_back(x);
        let g = (self.sum / AHEAD as f64).min(1.0);
        self.line.pop_front().unwrap().map(|v| v * g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segura_o_pico_e_nao_toca_no_resto() {
        let mut l = Limit::new(48000.0);
        let wave = |n: usize, a: f64| [a * (n as f64 * 0.05).sin(), a * (n as f64 * 0.031).cos()];
        for n in 0..5000 {
            let y = l.run(wave(n, 0.9));
            if n >= AHEAD {
                assert!((y[0] - wave(n - AHEAD, 0.9)[0]).abs() < 1e-9, "abaixo do teto só atrasa");
            }
        }
        for n in 5000..60000 {
            let y = l.run(wave(n, if n % 9000 < 3000 { 4.0 } else { 0.5 }));
            assert!(y[0].abs() <= CEILING + 1e-6 && y[1].abs() <= CEILING + 1e-6, "passou do teto: {y:?}");
        }
    }
}
