//! Liga os efeitos ao caminho do som: captura o "CABLE Output", processa e escreve na entrada padrão do
//! CamillaDSP (captura `Stdin`, F32_LE). Só em memória: nada de áudio vai para disco.
//! Uma vez ligado fica até o app fechar (neutro, não altera o som), para ligar e desligar sem corte.

use super::limit::{After, Limit, Meter};
use super::{Chain, Effects};
use crate::dsp::spatial::Ambiophonics;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject};

/// O que o usuário escolheu; a thread do som lê a cada pacote.
pub type Shared = Arc<Mutex<Job>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Job {
    pub fx: Effects,
    pub race: Ambiophonics,
    pub after: After,
}

impl Job {
    /// Precisa passar por aqui? Tudo que pode passar do teto conta: é este limiter que o segura sem distorcer.
    /// Só não depende do volume, que muda sem passar por aqui de novo.
    /// Filtro que só tira também: mexer na fase aumenta o pico (um passa-alta cortava 0,4% do som).
    pub fn active(&self) -> bool {
        let filter = self.after.correction.iter().chain(&self.after.eq).any(|b| b.enabled && (!b.kind.has_gain() || b.gain_db.abs() > 0.05));
        self.fx.active() || self.race.enabled || (self.after.limit && (filter || self.after.preamp_db > 0.0))
    }
}

/// Termina sozinha quando o CamillaDSP fecha (a escrita falha).
pub fn run(mut out: impl Write + Send + 'static, fx: Shared, device: String, rate: u32, on_error: impl Fn(Option<String>) + Send + 'static) {
    std::thread::spawn(move || {
        let _priority = Priority::audio();
        let mut work = Work { chain: Chain::new(rate as f64), limit: Limit::new(rate as f64), meter: Meter::new(rate as f64), real: Meter::new(rate as f64), job: Job::default(), shared: fx, bytes: vec![] };
        let mut notice = Notice { last: None, tell: on_error };
        loop {
            match capture(&mut out, &mut work, &device, rate, || notice.now(None)) {
                Ok(()) => return,
                // O cabo sumiu ou mudou de formato: avisa uma vez e tenta de novo.
                Err(e) => notice.now(Some(format!("captura do cabo: {}", e.message()))),
            }
            // Sem o cabo, silêncio: o CamillaDSP não fica preso esperando a entrada.
            if work.send(&mut out, &vec![0.0; rate as usize / 2 * 2]).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Avisa só quando muda: um erro novo, ou None quando a captura volta.
struct Notice<F: Fn(Option<String>)> {
    last: Option<String>,
    tell: F,
}
impl<F: Fn(Option<String>)> Notice<F> {
    fn now(&mut self, error: Option<String>) {
        if error != self.last {
            self.last.clone_from(&error);
            (self.tell)(error);
        }
    }
}

struct Work {
    chain: Chain,
    limit: Limit,
    meter: Meter,
    /// Mede o que saiu depois do limiter.
    real: Meter,
    job: Job,
    shared: Shared,
    bytes: Vec<u8>,
}

impl Work {
    fn send(&mut self, out: &mut impl Write, samples: &[f32]) -> std::io::Result<()> {
        // Se a tela está mudando os valores agora, usa os anteriores: o som não espera.
        if let Ok(job) = self.shared.try_lock() {
            if self.job != *job {
                self.job.clone_from(&job);
            }
        }
        if self.meter.set(&self.job.after) {
            self.real.set(&self.job.after);
            self.limit.reset();
        }
        self.bytes.clear();
        for s in samples.chunks_exact(2) {
            let y = self.chain.run([s[0] as f64, s[1] as f64], &self.job.fx, &self.job.race);
            let peak = self.meter.peak(y);
            let y = self.limit.run(y, peak);
            self.limit.check(self.real.peak(y));
            for v in y {
                self.bytes.extend((v as f32).to_le_bytes());
            }
        }
        out.write_all(&self.bytes)
    }
}

/// Prioridade de áudio do Windows (MMCSS), como o CamillaDSP usa: sem ela, um jogo ou uma compilação deixa esta thread sem vez.
struct Priority(windows::Win32::Foundation::HANDLE);
impl Priority {
    fn audio() -> Option<Self> {
        let mut task = 0;
        unsafe { AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut task) }.ok().map(Self)
    }
}
impl Drop for Priority {
    fn drop(&mut self) {
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

/// Som que juntou enquanto a thread estava sem vez (mais de 40 ms): fica só o fim, 20 ms. A saída já tocou silêncio
/// nesse tempo; entregar tudo encheria o CamillaDSP, que ficaria minutos tocando devagar e cortando.
fn drop_late(samples: &mut Vec<f32>, rate: u32) {
    let frames = samples.len() / 2;
    if frames > rate as usize / 25 {
        samples.drain(..(frames - rate as usize / 50) * 2);
    }
}

/// Fecha o evento do Windows ao sair, com erro ou sem.
struct Event(windows::Win32::Foundation::HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Ok = o CamillaDSP fechou; Err = a captura falhou.
fn capture(out: &mut impl Write, work: &mut Work, device: &str, rate: u32, mut heard: impl FnMut()) -> windows::core::Result<()> {
    listen(device, rate, |samples| {
        heard();
        work.send(out, samples).is_ok()
    })
}

/// Entrega o som de `device` (estéreo intercalado) a cada pacote, até `on` devolver false. Também usado por vis.rs.
pub fn listen(device: &str, rate: u32, mut on: impl FnMut(&[f32]) -> bool) -> windows::core::Result<()> {
    unsafe {
        let d = crate::dsp::output::find(eCapture, device)?;
        let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: 2,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
        let event = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(event.0)?;
        let input: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut samples: Vec<f32> = vec![];
        let mut fed = Instant::now();
        loop {
            WaitForSingleObject(event.0, 50);
            samples.clear();
            while input.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                input.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let n = frames as usize * 2;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    samples.resize(samples.len() + n, 0.0);
                } else {
                    samples.extend_from_slice(std::slice::from_raw_parts(data as *const f32, n));
                }
                input.ReleaseBuffer(frames)?;
            }
            drop_late(&mut samples, rate);
            if samples.is_empty() {
                // Cabo parado: silêncio no ritmo do relógio.
                if fed.elapsed() < Duration::from_millis(50) {
                    continue;
                }
                samples.resize((fed.elapsed().as_secs_f64().min(0.2) * rate as f64) as usize * 2, 0.0);
            }
            fed = Instant::now();
            if !on(&samples) {
                return Ok(());
            }
            // Quem recebe parou (o CamillaDSP, na troca de saída): joga fora o que juntou, para o som não atrasar.
            if fed.elapsed() > Duration::from_millis(100) {
                while input.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                    input.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    input.ReleaseBuffer(frames)?;
                }
                fed = Instant::now();
            }
        }
    }
}

/// Som de verdade: tom no cabo → efeitos → CamillaDSP → saída padrão, a −60 dB. Precisa do VB-CABLE e do Sintron fechado.
/// cargo test --release som_de_verdade -- --ignored --nocapture
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::{output, preset};
    use serde_json::{json, Value};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};

    /// 23/12/2026: com o computador ocupado, 200 ms acumulados foram entregues de uma vez e o som cortou a cada ~12 s
    /// por mais de 5 min (o CamillaDSP desacelerou para esvaziar a fila e passou do ponto).
    #[test]
    fn som_atrasado_e_descartado() {
        let burst = |frames: usize| (0..frames * 2).map(|n| n as f32).collect::<Vec<_>>();
        let mut late = burst(9600);
        drop_late(&mut late, 48000);
        assert_eq!(late, burst(9600)[(9600 - 960) * 2..], "fica o fim, com os canais no lugar");
        for normal in [0, 480, 960, 1920] {
            let mut x = burst(normal);
            drop_late(&mut x, 48000);
            assert_eq!(x, burst(normal), "pacote normal passa inteiro");
        }
    }

    /// O volume muda sem reabrir o caminho do som: a pré-amplificação conta mesmo com ele baixo.
    /// 27/12/2026: o erro da captura ficava na tela para sempre, mesmo com o som já de volta.
    #[test]
    fn erro_da_captura_some_quando_ela_volta() {
        let told = std::cell::RefCell::new(vec![]);
        let mut n = Notice { last: None, tell: |e| told.borrow_mut().push(e) };
        let e = || Some("sumiu".to_string());
        for now in [None, e(), e(), None, None, e()] {
            n.now(now);
        }
        assert_eq!(*told.borrow(), [e(), None, e()]);
    }

    #[test]
    fn preamplificacao_passa_pelo_limiter_em_qualquer_volume() {
        assert!(Job { after: After { gain_db: -20.0, preamp_db: 6.0, ..Default::default() }, ..Default::default() }.active());
        assert!(!Job { after: After { gain_db: -20.0, ..Default::default() }, ..Default::default() }.active());
    }

    #[test]
    fn thread_do_som_tem_prioridade() {
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
        std::thread::spawn(|| {
            let now = || unsafe { GetThreadPriority(GetCurrentThread()) };
            let before = now();
            let p = Priority::audio().expect("o Windows negou a prioridade de áudio");
            assert!(now() > before, "{before} → {}", now());
            drop(p);
            assert_eq!(now(), before);
        })
        .join()
        .unwrap();
    }

    fn play_tone(on: Arc<AtomicBool>, stop: Arc<AtomicBool>) {
        std::thread::spawn(move || unsafe {
            let d = output::find(eRender, "CABLE Input (VB-Audio Virtual Cable)").unwrap();
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
            let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 1_000_000, 0, &f, None).unwrap();
            let (size, r): (u32, IAudioRenderClient) = (client.GetBufferSize().unwrap(), client.GetService().unwrap());
            client.Start().unwrap();
            let mut n = 0u64;
            while !stop.load(Ordering::SeqCst) {
                let free = size - client.GetCurrentPadding().unwrap();
                let p = r.GetBuffer(free).unwrap() as *mut f32;
                for i in 0..free as usize {
                    let v = if on.load(Ordering::SeqCst) { 0.25 * (n as f64 * 100.0 * 2.0 * std::f64::consts::PI / 48000.0).sin() } else { 0.0 };
                    *p.add(2 * i) = v as f32;
                    *p.add(2 * i + 1) = v as f32;
                    n += 1;
                }
                r.ReleaseBuffer(free, 0).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        });
    }

    fn ask(cmds: &[Value]) -> Vec<Value> {
        let (mut s, _) = tungstenite::connect("ws://127.0.0.1:12351").unwrap();
        let r = cmds
            .iter()
            .map(|c| {
                s.send(tungstenite::Message::Text(c.to_string().into())).unwrap();
                let r: Value = serde_json::from_str(s.read().unwrap().to_text().unwrap()).unwrap();
                r.as_object().unwrap().values().next().unwrap().clone()
            })
            .collect();
        let _ = s.close(None);
        while s.read().is_ok() {}
        r
    }
    fn rms() -> f64 {
        ask(&[json!("GetPlaybackSignalRms")])[0]["value"][0].as_f64().unwrap()
    }
    fn wait(up: bool) -> u128 {
        let t = Instant::now();
        while (rms() > -90.0) != up {
            assert!(t.elapsed().as_secs() < 8, "o som não {}", if up { "chegou" } else { "parou" });
            std::thread::sleep(Duration::from_millis(5));
        }
        t.elapsed().as_millis()
    }

    #[test]
    #[ignore]
    fn som_de_verdade() {
        let t0 = Instant::now();
        let outs = output::list().unwrap();
        let out = output::pick(None, &outs).unwrap();
        let mut p = preset::Preset { preamp_db: -60.0, ..Default::default() };
        p.limiter.enabled = false;
        let mut d = preset::Devices { piped: true, playback_device: Some(out.into()), samplerate: output::rate(out).unwrap(), ..Default::default() };
        let file = std::env::temp_dir().join("sintron_stage.json");
        std::fs::write(&file, preset::to_camilla(&p, &d, true).to_string()).unwrap();
        let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/camilladsp-x86_64-pc-windows-msvc.exe");
        let mut cmd = Command::new(bin);
        cmd.arg("-p").arg("12351").arg(&file).stdin(Stdio::piped()).stdout(Stdio::null());
        let mut proc = crate::procjob::Managed::spawn(&mut cmd).unwrap();
        let fx = Shared::default();
        run(proc.child.stdin.take().unwrap(), fx.clone(), d.capture_device.clone(), 48000, |e| panic!("{e:?}"));
        let (on, stop) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        play_tone(on.clone(), stop.clone());
        std::thread::sleep(Duration::from_secs(2));
        eprintln!("[{:.2} s] som na saída: {:.1} dB", t0.elapsed().as_secs_f64(), rms());
        wait(true);
        let delay = |label: &str| {
            on.store(false, Ordering::SeqCst);
            let down = wait(false);
            std::thread::sleep(Duration::from_millis(300));
            on.store(true, Ordering::SeqCst);
            eprintln!("[{:.2} s] {label}: para em {down} ms, volta em {} ms", t0.elapsed().as_secs_f64(), wait(true));
            assert!(down < 700, "som atrasado");
        };
        delay("neutro");
        // Um efeito muda o som sem reiniciar nada.
        std::thread::sleep(Duration::from_millis(500));
        let before = rms();
        fx.lock().unwrap().fx.bass_db = 12.0;
        std::thread::sleep(Duration::from_secs(1));
        eprintln!("[{:.2} s] com graves: {before:.1} → {:.1} dB", t0.elapsed().as_secs_f64(), rms());
        assert!(rms() > before + 4.0);
        *fx.lock().unwrap() = Job::default();
        eprintln!("[{:.2} s] reabrindo", t0.elapsed().as_secs_f64());
        // Troca de saída: os fluxos reabrem com a entrada pela metade.
        d.chunksize = 2048;
        ask(&[json!({ "SetConfigJson": preset::to_camilla(&p, &d, true).to_string() })]);
        std::thread::sleep(Duration::from_secs(2));
        wait(true);
        d.chunksize = 1024;
        ask(&[json!({ "SetConfigJson": preset::to_camilla(&p, &d, true).to_string() })]);
        std::thread::sleep(Duration::from_secs(3));
        wait(true);
        delay("depois de reabrir");
        let mut drops = 0;
        for i in 0..200 {
            if rms() < -80.0 {
                drops += 1;
            }
            if i % 50 == 0 {
                let r = ask(&[json!("GetBufferLevel"), json!("GetRateAdjust"), json!("GetProcessingLoad"), json!("GetState")]);
                eprintln!("[{:.2} s] buffer {} ajuste {} carga {} estado {}", t0.elapsed().as_secs_f64(), r[0]["value"], r[1]["value"], r[2]["value"], r[3]["value"]);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        stop.store(true, Ordering::SeqCst);
        assert_eq!(drops, 0, "o som falhou");
    }
}
