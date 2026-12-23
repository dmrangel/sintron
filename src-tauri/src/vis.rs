//! Dados do visualizador: escuta o "CABLE Output" à parte do caminho do som (não interrompe nem altera a música),
//! calcula o espectro e manda para a tela. Só em memória, e só com o visualizador visível.

use crate::AppState;
use serde::Serialize;
use std::f64::consts::PI;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub const BANDS: usize = 48;
const WAVE: usize = 128;
const SIZE: usize = 2048;

/// Quadros por segundo pedidos pela tela (0 = desligado) e se a escuta já está rodando.
#[derive(Default)]
pub struct Vis(Mutex<(u32, bool)>);

#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    /// Graves a agudos, 0 a 255.
    bands: Vec<u8>,
    /// Forma da onda, -127 a 127.
    wave: Vec<i8>,
}

/// FFT de base 2, no lugar.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-2.0 * PI * k as f64 / len as f64).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + len / 2;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
}

/// As últimas amostras (mono) e o que a tela recebe delas.
struct Analyzer {
    last: Vec<f64>,
    fs: f64,
}

impl Analyzer {
    fn new(fs: f64) -> Self {
        Self { last: vec![0.0; SIZE], fs }
    }

    fn feed(&mut self, stereo: &[f32]) {
        self.last.extend(stereo.chunks_exact(2).map(|s| (s[0] + s[1]) as f64 / 2.0));
        self.last.drain(..self.last.len() - SIZE);
    }

    fn silent(&self) -> bool {
        self.last.iter().all(|v| v.abs() < 1e-4)
    }

    fn frame(&self) -> Frame {
        let mut re: Vec<f64> = self.last.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * PI * i as f64 / SIZE as f64).cos())).collect();
        let mut im = vec![0.0; SIZE];
        fft(&mut re, &mut im);
        let edge = |b: usize| 40.0 * 400f64.powf(b as f64 / BANDS as f64) * SIZE as f64 / self.fs;
        let bands = (0..BANDS)
            .map(|b| {
                let from = (edge(b).round() as usize).max(1);
                let to = (edge(b + 1).round() as usize).clamp(from + 1, SIZE / 2);
                let peak = (from..to).map(|i| re[i].hypot(im[i])).fold(0.0, f64::max) / (SIZE as f64 / 4.0);
                // A música tem menos energia nos agudos: compensa 3 dB por oitava a partir de 40 Hz.
                let level = 20.0 * peak.max(1e-9).log10() + 3.0 * 400f64.log2() * b as f64 / BANDS as f64;
                ((level + 60.0) / 55.0 * 255.0).clamp(0.0, 255.0) as u8
            })
            .collect();
        let tail = &self.last[SIZE - WAVE * 8..];
        Frame { bands, wave: tail.iter().step_by(8).map(|v| (v * 127.0).clamp(-127.0, 127.0) as i8).collect() }
    }
}

/// `fps` = 0 desliga.
#[tauri::command]
pub fn visualizer(app: AppHandle, state: State<'_, AppState>, fps: u32) {
    let mut v = state.vis.0.lock().unwrap();
    v.0 = fps.min(60);
    if v.0 > 0 && !v.1 {
        v.1 = true;
        std::thread::spawn(move || run(&app));
    }
}

fn run(app: &AppHandle) {
    let state = app.state::<AppState>();
    let fps = || state.vis.0.lock().unwrap().0;
    // Janela na bandeja ou minimizada: não escuta nem desenha.
    let visible = || app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    loop {
        {
            let mut v = state.vis.0.lock().unwrap();
            if v.0 == 0 {
                v.1 = false;
                return;
            }
        }
        if !visible() {
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        let (device, rate) = {
            let s = state.dsp.settings.lock().unwrap();
            (s.devices.capture_device.clone(), s.devices.capture_samplerate)
        };
        let mut a = Analyzer::new(rate as f64);
        let (mut sent, mut looked, mut heard) = (Instant::now(), Instant::now(), Instant::now());
        let done = crate::dsp::fx::stage::listen(&device, rate, |samples| {
            a.feed(samples);
            if looked.elapsed() > Duration::from_millis(500) {
                looked = Instant::now();
                if !visible() {
                    return false;
                }
            }
            let fps = fps();
            if fps == 0 {
                return false;
            }
            if !a.silent() {
                heard = Instant::now();
            }
            // Em silêncio, a imagem se apaga e para de gastar processador.
            if sent.elapsed().as_secs_f64() >= 0.9 / fps as f64 && heard.elapsed() < Duration::from_secs(3) {
                sent = Instant::now();
                let _ = app.emit_to("main", "spectrum", a.frame());
            }
            true
        });
        // Sem o VB-CABLE: a tela do equalizador já avisa. Tenta de novo depois.
        if done.is_err() {
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, a: f64) -> Analyzer {
        let mut an = Analyzer::new(48000.0);
        let s: Vec<f32> = (0..4800).flat_map(|n| [(a * (2.0 * PI * f * n as f64 / 48000.0).sin()) as f32; 2]).collect();
        s.chunks(960).for_each(|c| an.feed(c));
        an
    }

    #[test]
    fn cada_tom_acende_a_faixa_dele() {
        for f in [60.0, 440.0, 1000.0, 8000.0] {
            let bands = tone(f, 0.3).frame().bands;
            let top = (0..BANDS).max_by_key(|b| bands[*b]).unwrap();
            let expected = (f / 40.0f64).log(400.0) * BANDS as f64;
            assert!((top as f64 + 0.5 - expected).abs() < 2.5, "{f} Hz: faixa {top}, esperada {expected:.1}");
            assert!(bands[top] > 150);
        }
    }

    #[test]
    fn silencio_fica_apagado() {
        let a = tone(440.0, 0.0);
        assert!(a.silent());
        let f = a.frame();
        assert!(f.bands.iter().all(|b| *b == 0) && f.wave.iter().all(|v| *v == 0));
        assert_eq!((f.bands.len(), f.wave.len()), (BANDS, WAVE));
    }

    /// Só escuta o que estiver tocando, com o Sintron aberto ou não: cargo test escuta_o_cabo -- --ignored --nocapture
    #[test]
    #[ignore]
    fn escuta_o_cabo() {
        let mut a = Analyzer::new(48000.0);
        let (start, mut last, mut frames) = (Instant::now(), Instant::now(), 0);
        let mut work = Duration::ZERO;
        crate::dsp::fx::stage::listen("CABLE Output (VB-Audio Virtual Cable)", 48000, |s| {
            a.feed(s);
            if last.elapsed() > Duration::from_millis(30) {
                last = Instant::now();
                let f = a.frame();
                work += last.elapsed();
                frames += 1;
                if frames % 20 == 0 {
                    eprintln!("{:?}", f.bands);
                }
            }
            start.elapsed() < Duration::from_secs(4)
        })
        .unwrap();
        eprintln!("{frames} quadros, {:?} de cálculo por quadro", work / frames.max(1));
        assert!(frames > 60);
    }
}
