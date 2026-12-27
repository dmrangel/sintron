//! CamillaDSP 4.1.3 como sidecar: captura o "CABLE Output" (para onde o Edge do player toca),
//! aplica o preset e toca na saída escolhida ou na padrão do Windows (output.rs). Controle por WebSocket (SetConfigJson, Get*).
//!
//! - O binário vem de src-tauri/binaries/camilladsp-x86_64-pc-windows-msvc.exe (externalBin do
//!   Tauri, copiado para o lado do sintron.exe no build). SINTRON_CAMILLADSP sobrescreve o caminho.
//! - Preso a um Job Object (procjob.rs): fechar o app não deixa camilladsp.exe órfão.
//! - Supervisor: se o processo cair (ex.: dispositivo removido), reinicia com espera crescente.

pub mod extras;
pub mod fx;
pub mod output;
pub mod preset;
pub mod spatial;
#[cfg(test)]
mod real_tests;

use crate::config;
use crate::procjob::{self, Managed};
use preset::{Devices, Preset};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const WS_PORT: u16 = 12340;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DspSettings {
    pub enabled: bool,
    pub preset: Preset,
    /// Volume do app (0–100), aplicado no volume principal do CamillaDSP.
    #[serde(default = "full_volume")]
    pub volume: f64,
    #[serde(default)]
    pub devices: Devices,
}

fn full_volume() -> f64 {
    100.0
}

impl Default for DspSettings {
    fn default() -> Self {
        Self { enabled: true, preset: Preset::default(), volume: full_volume(), devices: Devices::default() }
    }
}

pub struct Dsp {
    pub settings: Mutex<DspSettings>,
    /// Saída em uso e a taxa dela.
    output: Mutex<Option<(String, u32)>>,
    /// Taxa do cabo. None = o VB-CABLE não está instalado: o som toca direto, sem o CamillaDSP.
    cable: Mutex<Option<u32>>,
    proc: Mutex<Option<Managed>>,
    /// Efeitos em uso, lidos pela thread do som, e se ela já entrou no caminho (fx::stage).
    effects: fx::stage::Shared,
    staged: AtomicBool,
    shutting_down: AtomicBool,
    pub last_error: Mutex<Option<String>>,
    /// O Sintron não consegue ouvir o cabo. Quem apaga é a própria thread do som, quando volta.
    capture_error: Arc<Mutex<Option<String>>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DspStatus {
    pub running: bool,
    /// O VB-CABLE está instalado?
    pub cable: bool,
    pub state: Option<String>,
    pub capture_rms: Option<Vec<f64>>,
    pub playback_rms: Option<Vec<f64>>,
    pub clipped_samples: Option<u64>,
    pub load: Option<f64>,
    pub error: Option<String>,
}

fn settings_path() -> PathBuf {
    config::roaming_dir().join("dsp.json")
}

pub fn presets_dir() -> PathBuf {
    config::roaming_dir().join("presets")
}

fn config_path() -> PathBuf {
    config::local_dir().join("camilladsp.yml")
}

fn log_path() -> PathBuf {
    config::local_dir().join("camilladsp.log")
}

fn binary() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("SINTRON_CAMILLADSP") {
        return Ok(PathBuf::from(p));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let p = exe.parent().ok_or("sem pasta do executável")?.join("camilladsp.exe");
    if p.exists() { Ok(p) } else { Err(format!("camilladsp.exe não encontrado em {}", p.display())) }
}

impl Dsp {
    pub fn new() -> Self {
        let settings = config::read_json(&settings_path()).unwrap_or_default();
        Self { settings: Mutex::new(settings), output: Mutex::new(None), cable: Mutex::new(None), proc: Mutex::new(None), effects: Default::default(), staged: AtomicBool::new(false), shutting_down: AtomicBool::new(false), last_error: Default::default(), capture_error: Default::default() }
    }

    fn camilla_config(&self) -> Value {
        let s = self.settings.lock().unwrap();
        let mut devices = on_output(&s.devices, self.output.lock().unwrap().as_ref());
        devices.piped = self.staged.load(Ordering::SeqCst);
        // Direto do cabo, o CamillaDSP só aceita a taxa dele, que numa instalação nova pode não ser 48000 Hz.
        // Com os efeitos no caminho quem captura é o Sintron, e o Windows converte.
        if let (false, Some(rate)) = (devices.piped, *self.cable.lock().unwrap()) {
            devices.capture_samplerate = rate;
        }
        preset::to_camilla(&s.preset, &devices, s.enabled)
    }

    pub fn current_output(&self) -> Option<String> {
        self.output.lock().unwrap().as_ref().map(|(n, _)| n.clone())
    }

    pub fn has_cable(&self) -> bool {
        self.cable.lock().unwrap().is_some()
    }

    fn refresh_cable(&self) {
        *self.cable.lock().unwrap() = self.cable_rate();
    }

    fn cable_rate(&self) -> Option<u32> {
        let name = self.settings.lock().unwrap().devices.capture_device.clone();
        output::rate_of(windows::Win32::Media::Audio::eCapture, &name)
    }

    /// Confere onde o som deve sair agora. Devolve true se mudou (fone que saiu ou voltou, outra padrão…).
    /// `check_rate`: relê a taxa mesmo na mesma saída (mudar o formato no Windows derruba o CamillaDSP).
    pub fn refresh_output(&self, check_rate: bool) -> bool {
        // Falha ao listar não é "sem saída": fica como está.
        let Ok(outputs) = output::list() else { return false };
        let chosen = self.settings.lock().unwrap().devices.playback_device.clone();
        let Some(name) = output::pick(chosen.as_deref(), &outputs) else { return false };
        if !check_rate && self.current_output().as_deref() == Some(name) {
            return false;
        }
        // Aparelho ainda chegando: tenta na próxima volta.
        let Some(rate) = output::rate(name) else { return false };
        let now = Some((name.to_owned(), rate));
        let mut output = self.output.lock().unwrap();
        let moved = *output != now;
        *output = now;
        moved
    }

    fn save_settings(&self) -> Result<(), String> {
        config::write_json(&settings_path(), || self.settings.lock().unwrap().clone())
    }

    fn write_config_file(&self) -> Result<(), String> {
        std::fs::create_dir_all(config::local_dir()).map_err(|e| e.to_string())?;
        // JSON é YAML válido: o CamillaDSP lê direto.
        std::fs::write(config_path(), serde_json::to_string_pretty(&self.camilla_config()).unwrap()).map_err(|e| e.to_string())
    }

    /// Passa os efeitos para a thread do som. Devolve true se ela precisa entrar no caminho agora.
    fn sync_effects(&self) -> bool {
        // Com as configurações presas: o volume pode mudar agora, e o antigo não pode ficar por cima.
        let s = self.settings.lock().unwrap();
        let job = job(&s);
        let active = job.active();
        *self.effects.lock().unwrap() = job;
        active && !self.staged.swap(true, Ordering::SeqCst)
    }

    /// Inicia o CamillaDSP. `restart`: troca o que está aberto; senão, só se não houver um vivo.
    fn spawn(&self, restart: bool) -> Result<(), String> {
        let mut proc = self.proc.lock().unwrap();
        if !restart && proc.as_mut().is_some_and(|p| p.running()) {
            return Ok(());
        }
        if let Some(p) = proc.take() {
            p.stop();
        }
        self.sync_effects();
        let staged = self.staged.load(Ordering::SeqCst);
        self.write_config_file()?;
        let mut cmd = Command::new(binary()?);
        let gain = extras::percent_to_db(self.settings.lock().unwrap().volume);
        cmd.arg("-p").arg(WS_PORT.to_string()).arg("-o").arg(log_path()).arg(format!("--gain={gain}")).arg(config_path());
        if staged {
            cmd.stdin(Stdio::piped());
        }
        procjob::hide_console(&mut cmd);
        let mut p = Managed::spawn(&mut cmd).map_err(|e| format!("não iniciei o CamillaDSP: {e}"))?;
        if let Some(input) = p.child.stdin.take() {
            let d = self.settings.lock().unwrap().devices.clone();
            let error = self.capture_error.clone();
            *error.lock().unwrap() = None;
            fx::stage::run(input, self.effects.clone(), d.capture_device, d.capture_samplerate, move |e| *error.lock().unwrap() = e);
        }
        *proc = Some(p);
        Ok(())
    }

    /// Envia comandos e devolve as respostas (uma conexão, vários comandos).
    pub fn ws(&self, cmds: &[Value]) -> Result<Vec<Value>, String> {
        talk(WS_PORT, Duration::from_secs(3), cmds)
    }

    /// Salva as configurações e aplica ao vivo (SetConfigJson). Se o CamillaDSP ainda está subindo,
    /// o arquivo de config já atualizado vale na próxima inicialização.
    pub fn apply(&self) -> Result<(), String> {
        self.save_settings()?;
        if self.has_cable() && self.sync_effects() {
            // A entrada do som muda: um processo novo começa com o caminho limpo.
            return self.spawn(true);
        }
        if !self.has_cable() {
            // Guardado para quando houver cabo.
            return Ok(());
        }
        self.write_config_file()?;
        let cfg = self.camilla_config().to_string();
        let mut last = String::new();
        for _ in 0..3 {
            match self.ws(&[json!({ "SetConfigJson": cfg })]) {
                Ok(r) => {
                    let res = &r[0]["SetConfigJson"]["result"];
                    if res == "Ok" {
                        return Ok(());
                    }
                    last = format!("CamillaDSP recusou a config: {res}");
                }
                Err(e) => last = e,
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(last)
    }

    /// Volume do app ao vivo (SetVolume no fader Main; não recarrega a config).
    pub fn set_volume(&self, percent: f64) -> Result<(), String> {
        {
            let mut s = self.settings.lock().unwrap();
            s.volume = percent.clamp(0.0, 100.0);
            *self.effects.lock().unwrap() = job(&s);
        }
        self.save_settings()?;
        if !self.has_cable() {
            return Ok(());
        }
        let r = self.ws(&[json!({ "SetVolume": extras::percent_to_db(percent) })])?;
        match r[0]["SetVolume"]["result"].as_str() {
            Some("Ok") => Ok(()),
            other => Err(format!("SetVolume: {other:?}")),
        }
    }

    pub fn status(&self) -> DspStatus {
        let running = self.proc.lock().unwrap().as_mut().is_some_and(|p| p.running());
        let mut st = DspStatus { running, cable: self.has_cable(), state: None, capture_rms: None, playback_rms: None, clipped_samples: None, load: None, error: self.capture_error.lock().unwrap().clone().or(self.last_error.lock().unwrap().clone()) };
        if !running {
            return st;
        }
        let cmds = ["GetState", "GetCaptureSignalRms", "GetPlaybackSignalRms", "GetClippedSamples", "GetProcessingLoad"].map(|c| json!(c));
        if let Ok(r) = self.ws(&cmds) {
            let v = |i: usize, k: &str| r.get(i).map(|x| x[k]["value"].clone()).unwrap_or(Value::Null);
            st.state = v(0, "GetState").as_str().map(str::to_owned);
            st.capture_rms = serde_json::from_value(v(1, "GetCaptureSignalRms")).ok();
            st.playback_rms = serde_json::from_value(v(2, "GetPlaybackSignalRms")).ok();
            st.clipped_samples = v(3, "GetClippedSamples").as_u64();
            st.load = v(4, "GetProcessingLoad").as_f64();
        }
        st
    }

    pub fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.proc.lock().unwrap().take();
    }
}

/// O que a thread do som precisa saber: os efeitos dela e o que o CamillaDSP soma depois.
fn job(s: &DspSettings) -> fx::stage::Job {
    let p = &s.preset;
    let volume = extras::percent_to_db(s.volume);
    if !s.enabled {
        return fx::stage::Job { after: fx::limit::After { limit: p.limiter.enabled, gain_db: volume, ..Default::default() }, ..Default::default() };
    }
    let correction = p.correction.as_ref().filter(|c| c.enabled);
    fx::stage::Job {
        fx: p.effects.clone(),
        race: p.ambiophonics.clone(),
        after: fx::limit::After {
            limit: p.limiter.enabled,
            gain_db: volume,
            preamp_db: p.preamp_db + correction.map_or(0.0, |c| c.preamp_db),
            correction: [correction.map_or(vec![], |c| c.filters.clone()), extras::protection_bands(&p.protection), extras::loudness_bands(&p.loudness, volume)].concat(),
            eq: p.filters.clone(),
            target: p.eq_target,
        },
    }
}

/// A saída em uso no lugar da escolhida, com a taxa dela.
fn on_output(devices: &Devices, output: Option<&(String, u32)>) -> Devices {
    let mut d = devices.clone();
    d.playback_device = output.map(|(name, _)| name.clone());
    if let Some((_, rate)) = output {
        d.samplerate = *rate;
    }
    d
}

fn log_tail() -> String {
    let text = std::fs::read_to_string(log_path()).unwrap_or_default();
    text.lines().rev().find(|l| l.contains("ERROR") || l.contains("WARN")).unwrap_or("").chars().take(300).collect()
}

fn note(app: &AppHandle, text: &str) {
    crate::logbook::write("som", text);
    let _ = app.emit("dsp-log", text);
}

/// Conversa com o CamillaDSP com limite de tempo: se ele travar, volume, ajustes e o supervisor não travam junto.
fn talk(port: u16, limit: Duration, cmds: &[Value]) -> Result<Vec<Value>, String> {
    let fail = |e: String| format!("WebSocket do CamillaDSP: {e}");
    let stream = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), limit).map_err(|e| fail(e.to_string()))?;
    stream.set_read_timeout(Some(limit)).and_then(|_| stream.set_write_timeout(Some(limit))).map_err(|e| fail(e.to_string()))?;
    let (mut sock, _) = tungstenite::client(format!("ws://127.0.0.1:{port}"), stream).map_err(|e| fail(e.to_string()))?;
    let mut out = vec![];
    for c in cmds {
        sock.send(tungstenite::Message::Text(c.to_string().into())).map_err(|e| fail(e.to_string()))?;
        loop {
            match sock.read().map_err(|e| fail(e.to_string()))? {
                tungstenite::Message::Text(t) => {
                    out.push(serde_json::from_str(t.as_str()).unwrap_or(Value::Null));
                    break;
                }
                tungstenite::Message::Close(_) => return Err(fail("fechado".into())),
                _ => continue,
            }
        }
    }
    let _ = sock.close(None);
    Ok(out)
}

/// Inicia o CamillaDSP e um supervisor que o reinicia se cair.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let dsp = &app.state::<crate::AppState>().dsp;
        let mut backoff = Duration::from_secs(2);
        let mut started_at = Instant::now();
        let (mut asked_at, mut silent) = (Instant::now(), 0);
        // Cabo desativado ou desinstalado com tudo aberto: sem isto a tela dizia "DSP ativo" sem som.
        let (mut cable_at, mut no_cable) = (Instant::now(), 0);
        loop {
            if dsp.shutting_down.load(Ordering::SeqCst) {
                return;
            }
            let mut running = dsp.proc.lock().unwrap().as_mut().is_some_and(|p| p.running());
            if running && cable_at.elapsed() > Duration::from_secs(3) {
                cable_at = Instant::now();
                // Uma falha isolada do Windows não conta.
                no_cable = if dsp.cable_rate().is_some() { 0 } else { no_cable + 1 };
                if no_cable >= 2 {
                    no_cable = 0;
                    note(&app, "o VB-CABLE sumiu; parando o CamillaDSP");
                    if let Some(p) = dsp.proc.lock().unwrap().take() {
                        p.stop();
                    }
                    running = false;
                }
            }
            if !running {
                dsp.refresh_cable();
                if !dsp.has_cable() {
                    // Sem o cabo não há o que processar; assim que for instalado, começa.
                    dsp.proc.lock().unwrap().take();
                    *dsp.last_error.lock().unwrap() = None;
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }
            }
            let moved = dsp.refresh_output(!running);
            if moved {
                note(&app, &format!("som em: {}", dsp.current_output().unwrap_or_default()));
                backoff = Duration::from_secs(2);
                // Se ele caiu junto com a saída, o reinício abaixo já usa a nova.
                if running {
                    if let Err(e) = dsp.apply() {
                        *dsp.last_error.lock().unwrap() = Some(e);
                    }
                }
            }
            if !running {
                let had_proc = dsp.proc.lock().unwrap().is_some();
                if had_proc {
                    let msg = format!("CamillaDSP parou; reiniciando. {}", log_tail());
                    *dsp.last_error.lock().unwrap() = Some(msg.clone());
                    note(&app, &msg);
                    if !moved {
                        std::thread::sleep(backoff);
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                }
                match dsp.spawn(false) {
                    Ok(()) => {
                        started_at = Instant::now();
                        note(&app, "CamillaDSP iniciado");
                    }
                    Err(e) => {
                        *dsp.last_error.lock().unwrap() = Some(e.clone());
                        note(&app, &e);
                        std::thread::sleep(backoff);
                        backoff = (backoff * 2).min(Duration::from_secs(30));
                    }
                }
            } else if asked_at.elapsed() > Duration::from_secs(10) && started_at.elapsed() > Duration::from_secs(20) {
                // Vivo mas sem responder três vezes seguidas: travou. Abre outro.
                asked_at = Instant::now();
                silent = if dsp.ws(&[json!("GetState")]).is_ok() { 0 } else { silent + 1 };
                if silent >= 3 {
                    silent = 0;
                    note(&app, "CamillaDSP travou; reiniciando");
                    if let Some(p) = dsp.proc.lock().unwrap().take() {
                        p.stop();
                    }
                }
            } else if started_at.elapsed() > Duration::from_secs(60) {
                backoff = Duration::from_secs(2);
                if dsp.last_error.lock().unwrap().take().is_some() {
                    note(&app, "CamillaDSP estável");
                }
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saída nova pode ter outra taxa (Bluetooth costuma ser 44100), e o WASAPI só aceita a dela.
    /// 26/12/2026: sem limite de tempo, um CamillaDSP travado prendia o volume, os ajustes e o próprio supervisor.
    #[test]
    fn camilladsp_travado_nao_prende_o_app() {
        // Aceita a conexão e nunca responde.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let start = Instant::now();
        assert!(talk(silent.local_addr().unwrap().port(), Duration::from_millis(200), &[json!("GetState")]).is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn config_segue_a_saida_em_uso() {
        let s = DspSettings::default();
        let cfg = preset::to_camilla(&s.preset, &on_output(&s.devices, Some(&("Fones BT".into(), 44100))), true);
        let d = &cfg["devices"];
        assert_eq!((d["playback"]["device"].as_str(), d["samplerate"].as_u64(), d["capture_samplerate"].as_u64()), (Some("Fones BT"), Some(44100), Some(48000)));
    }

    /// Numa instalação nova o cabo pode vir em 44100 Hz, e o CamillaDSP recusava abrir com 48000 fixo.
    #[test]
    fn config_segue_a_taxa_do_cabo() {
        let dsp = Dsp::new();
        *dsp.settings.lock().unwrap() = DspSettings::default();
        let rate = || dsp.camilla_config()["devices"]["capture_samplerate"].as_u64();
        *dsp.cable.lock().unwrap() = Some(44100);
        assert_eq!(rate(), Some(44100));
        dsp.staged.store(true, Ordering::SeqCst);
        assert_eq!(rate(), Some(48000), "com os efeitos quem captura é o Sintron, sempre em 48000");
    }

    /// O equalizador é o propósito do app: numa instalação nova ele já vem ligado.
    #[test]
    fn dsp_ligado_por_padrao() {
        assert!(DspSettings::default().enabled);
    }

    /// O primeiro efeito põe a thread do som no caminho; dali em diante, ligar e desligar não reinicia nada.
    /// Abre o CamillaDSP de verdade (mudo): com o Sintron fechado, cargo test efeito_ao_vivo -- --ignored
    #[test]
    #[ignore]
    fn efeito_ao_vivo() {
        let dir = std::env::temp_dir().join(format!("sintron_vivo_{}", std::process::id()));
        std::env::set_var("APPDATA", dir.join("r"));
        std::env::set_var("LOCALAPPDATA", dir.join("l"));
        std::env::set_var("SINTRON_CAMILLADSP", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/camilladsp-x86_64-pc-windows-msvc.exe"));
        let dsp = Dsp::new();
        dsp.settings.lock().unwrap().volume = 0.0;
        dsp.refresh_output(true);
        dsp.refresh_cable();
        dsp.spawn(false).unwrap();
        let pid = || dsp.proc.lock().unwrap().as_ref().unwrap().child.id();
        let source = || {
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(200));
                if let Ok(r) = dsp.ws(&[json!("GetConfigJson"), json!("GetState")]) {
                    if r[1]["GetState"]["value"] != "Inactive" && r[1]["GetState"]["value"] != "Starting" {
                        let c: Value = serde_json::from_str(r[0]["GetConfigJson"]["value"].as_str().unwrap()).unwrap();
                        return c["devices"]["capture"]["type"].as_str().unwrap().to_owned();
                    }
                }
            }
            panic!("o CamillaDSP não começou: {:?}", dsp.last_error.lock().unwrap());
        };
        assert_eq!(source(), "Wasapi");
        let first = pid();
        dsp.settings.lock().unwrap().preset.effects.reverb = 30.0;
        dsp.apply().unwrap();
        assert_eq!(source(), "Stdin");
        let second = pid();
        assert_ne!(first, second);
        for reverb in [0.0, 50.0] {
            dsp.settings.lock().unwrap().preset.effects.reverb = reverb;
            dsp.apply().unwrap();
            assert_eq!(dsp.effects.lock().unwrap().fx.reverb, reverb);
        }
        // Se cair, o supervisor reabre já com a entrada nova.
        dsp.proc.lock().unwrap().as_mut().unwrap().child.kill().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        dsp.spawn(false).unwrap();
        assert_eq!(source(), "Stdin");
        assert_ne!(pid(), second);
        assert_eq!(*dsp.last_error.lock().unwrap(), None);
        dsp.shutdown();
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
