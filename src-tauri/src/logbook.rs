//! Registro de problemas em %LOCALAPPDATA%\Sintron\sintron.log (e sintron.1.log, o anterior): travamentos da janela,
//! erros da tela e do som, falhas do programa e o uso de memória. Só fica no computador; o usuário manda se quiser.
//! Sem endereços de músicas e listas, chaves nem o nome da pasta do usuário.

use crate::{appmode, config, player, AppState};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const MAX: u64 = 1_000_000;

struct Book {
    dir: PathBuf,
    last: String,
    repeats: u32,
}

static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(|| Mutex::new(Book { dir: config::local_dir(), last: String::new(), repeats: 0 }));

fn path(dir: &Path) -> PathBuf {
    dir.join("sintron.log")
}

fn local_time() -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Uma linha curta, sem dados pessoais: endereços do Spotify, Client ID e tokens são sequências longas com letras e números.
fn clean(text: &str) -> String {
    let mut text = text.to_owned();
    if let Ok(home) = std::env::var("USERPROFILE") {
        text = text.replace(&home, "~").replace(&home.replace('\\', "/"), "~");
    }
    let mut out = String::new();
    let mut word = String::new();
    let end = |word: &mut String, out: &mut String| {
        let secret = word.len() >= 20 && word.bytes().any(|b| b.is_ascii_digit()) && word.bytes().any(|b| b.is_ascii_alphabetic());
        out.push_str(if secret { "…" } else { word });
        word.clear();
    };
    for c in text.chars().take(1500) {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            word.push(c);
            continue;
        }
        end(&mut word, &mut out);
        out.push(if c.is_control() { ' ' } else { c });
    }
    end(&mut word, &mut out);
    out.trim().to_owned()
}

impl Book {
    fn write(&mut self, kind: &str, text: &str) -> std::io::Result<()> {
        let line = format!("[{kind}] {}", clean(text));
        // O mesmo erro em laço não enche o arquivo.
        if line == self.last {
            self.repeats += 1;
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let file = path(&self.dir);
        if std::fs::metadata(&file).is_ok_and(|m| m.len() > MAX) {
            // Aberto em outro programa: segue no mesmo, em vez de parar de registrar.
            let _ = std::fs::rename(&file, self.dir.join("sintron.1.log"));
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
        let now = local_time();
        if self.repeats > 0 {
            writeln!(f, "{now} (a linha anterior se repetiu {} vezes)", self.repeats)?;
        }
        writeln!(f, "{now} {line}")?;
        (self.last, self.repeats) = (line, 0);
        Ok(())
    }
}

pub fn write(kind: &str, text: &str) {
    if cfg!(test) {
        return;
    }
    let _ = BOOK.lock().unwrap_or_else(|e| e.into_inner()).write(kind, text);
}

/// O programa falhou num ponto não previsto: o motivo e o lugar vão para o registro.
pub fn catch_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write("FALHA", &format!("{info} (thread {})", std::thread::current().name().unwrap_or("sem nome")));
        before(info);
    }));
}

/// Avisa uma vez quando algo para de responder e outra quando volta.
#[derive(Default)]
struct Watch {
    stuck: bool,
}

impl Watch {
    fn check(&mut self, who: &str, silent: Duration, limit: Duration) -> Option<String> {
        let stuck = silent > limit;
        if stuck == self.stuck {
            return None;
        }
        self.stuck = stuck;
        Some(if stuck { format!("{who} parou de responder há {} s", silent.as_secs()) } else { format!("{who} voltou a responder") })
    }
}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static MAIN: AtomicU64 = AtomicU64::new(0);
static SCREEN: AtomicU64 = AtomicU64::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(false);
fn now() -> u64 {
    START.elapsed().as_millis() as u64
}

/// A tela chama a cada 5 s.
#[tauri::command]
pub async fn ui_alive() {
    SCREEN.store(now(), Ordering::Relaxed);
}

/// Erro da tela.
#[tauri::command]
pub async fn log_ui(text: String) {
    write("tela", &text);
}

#[tauri::command]
pub async fn open_log() -> Result<(), String> {
    write("app", "registro aberto pelo usuário");
    tauri_plugin_opener::reveal_item_in_dir(path(&config::local_dir())).map_err(|e| format!("não abri a pasta do registro: {e}"))
}

/// Memória (MB), recursos abertos e quantidade, por programa, do Sintron e do que ele abriu.
fn usage() -> BTreeMap<String, (u64, u32, u32)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::System::Threading::*;
    let mut all = vec![];
    let mut out = BTreeMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut p) != 0;
        while more {
            let len = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            all.push((p.th32ProcessID, p.th32ParentProcessID, String::from_utf16_lossy(&p.szExeFile[..len])));
            more = Process32NextW(snap, &mut p) != 0;
        }
        CloseHandle(snap);
        let mut ours = vec![std::process::id()];
        let mut i = 0;
        while i < ours.len() {
            let parent = ours[i];
            for (id, _, _) in all.iter().filter(|(_, up, _)| *up == parent) {
                if !ours.contains(id) {
                    ours.push(*id);
                }
            }
            i += 1;
        }
        for (id, _, name) in all.iter().filter(|(id, _, _)| ours.contains(id)) {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *id);
            if h.is_null() {
                continue;
            }
            let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            let mut handles = 0;
            K32GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&m) as u32);
            GetProcessHandleCount(h, &mut handles);
            CloseHandle(h);
            let e = out.entry(name.trim_end_matches(".exe").to_owned()).or_insert((0, 0, 0));
            *e = (e.0 + m.PrivateUsage as u64 / 1_048_576, e.1 + handles, e.2 + 1);
        }
    }
    out
}

fn report(app: &AppHandle) -> (String, u64) {
    let used = usage();
    let parts: Vec<_> = used.iter().map(|(n, (mb, handles, count))| format!("{n} {mb} MB ({count} processos, {handles} recursos)")).collect();
    let s = app.state::<AppState>().dsp.status();
    let minutes = START.elapsed().as_secs() / 60;
    let line = format!(
        "aberto há {}h{:02}; {}; som: {} carga {:.0}% cortes {}",
        minutes / 60,
        minutes % 60,
        parts.join(", "),
        if s.running { s.state.as_deref().unwrap_or("sem resposta") } else { "parado" },
        s.load.unwrap_or(0.0),
        s.clipped_samples.unwrap_or(0),
    );
    (line, used.get("msedgewebview2").map_or(0, |u| u.0))
}

/// Vigia a janela e a tela e anota a memória. Uma thread só dele: funciona com o resto travado.
pub fn start(app: AppHandle) {
    let mode = if appmode::on(&app) { "aplicativo do Spotify" } else { "Premium" };
    write("app", &format!("Sintron {} aberto, modo {mode}", app.package_info().version));
    std::thread::spawn(move || {
        const TICK: Duration = Duration::from_secs(5);
        let (mut window, mut screen) = (Watch::default(), Watch::default());
        let mut asked = 0;
        let mut shown_at = None;
        let mut noted: Option<Instant> = None;
        // Avisa ao passar de 1 GB e a cada vez que dobrar.
        let mut alarm = 1000;
        let mut last = Instant::now();
        MAIN.store(now(), Ordering::Relaxed);
        loop {
            std::thread::sleep(TICK);
            let gap = last.elapsed();
            last = Instant::now();
            if gap > TICK * 6 {
                write("app", &format!("computador suspenso ou sem vez por {} s", gap.as_secs()));
                MAIN.store(now(), Ordering::Relaxed);
                asked = 0;
                shown_at = None;
                continue;
            }
            // Um pedido por vez: com a janela travada eles se acumulariam.
            let answered = MAIN.load(Ordering::Relaxed);
            if answered >= asked {
                asked = now();
                let h = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let w = h.get_webview_window("main");
                    VISIBLE.store(w.is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)), Ordering::Relaxed);
                    MAIN.store(now(), Ordering::Relaxed);
                });
            }
            let silent = |seen: u64| Duration::from_millis(now().saturating_sub(seen));
            if let Some(t) = window.check("a janela", silent(answered), Duration::from_secs(15)) {
                write("TRAVOU", &t);
            }
            // Escondida ou coberta, o Windows deixa a tela responder só de minuto em minuto.
            if VISIBLE.load(Ordering::Relaxed) {
                let shown: &Instant = shown_at.get_or_insert_with(Instant::now);
                let quiet = silent(SCREEN.load(Ordering::Relaxed)).min(shown.elapsed());
                if let Some(t) = screen.check("a tela", quiet, Duration::from_secs(150)) {
                    write("TRAVOU", &t);
                }
            } else {
                shown_at = None;
            }
            let due = match noted {
                None => START.elapsed() > Duration::from_secs(60),
                Some(at) => at.elapsed() > Duration::from_secs(600),
            };
            if due {
                noted = Some(Instant::now());
                let (line, screen_mb) = report(&app);
                write("uso", &line);
                if screen_mb > alarm {
                    alarm = screen_mb * 2;
                    player::log_line(&app, &format!("a tela está usando memória demais: {screen_mb} MB"));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registro_sem_dados_pessoais() {
        assert_eq!(clean("tocando de: spotify:playlist:37i9dQZF1EYkqdzj48dyYq"), "tocando de: spotify:playlist:…");
        assert_eq!(clean("client_id=0123456789abcdef0123456789abcdef&x=1\nfim"), "client_id=…&x=1 fim");
        assert_eq!(clean("Alto-falantes (Realtek High Definition Audio) em 48000 Hz"), "Alto-falantes (Realtek High Definition Audio) em 48000 Hz");
        if let Ok(home) = std::env::var("USERPROFILE") {
            assert_eq!(clean(&format!(r"não abri {home}\x.json")), r"não abri ~\x.json");
        }
    }

    #[test]
    fn registro_nao_cresce_sem_limite() {
        let dir = std::env::temp_dir().join(format!("sintron-registro-{}", std::process::id()));
        let mut b = Book { dir: dir.clone(), last: String::new(), repeats: 0 };
        for _ in 0..50 {
            b.write("som", "CamillaDSP parou").unwrap();
        }
        b.write("som", "voltou").unwrap();
        let text = std::fs::read_to_string(path(&dir)).unwrap();
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(text.contains("se repetiu 49 vezes"));
        std::fs::write(path(&dir), vec![b'x'; MAX as usize + 1]).unwrap();
        b.write("som", "arquivo novo").unwrap();
        assert!(std::fs::metadata(path(&dir)).unwrap().len() < 200 && dir.join("sintron.1.log").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 27/12/2026: com o arquivo antigo aberto em outro programa, o registro parava de vez ao chegar ao limite.
    #[test]
    fn sem_poder_girar_o_arquivo_continua_registrando() {
        let dir = std::env::temp_dir().join(format!("sintron-registro-preso-{}", std::process::id()));
        // Uma pasta no lugar do arquivo antigo: renomear por cima dela falha.
        std::fs::create_dir_all(dir.join("sintron.1.log").join("x")).unwrap();
        std::fs::write(path(&dir), vec![b'x'; MAX as usize + 1]).unwrap();
        let mut b = Book { dir: dir.clone(), last: String::new(), repeats: 0 };
        b.write("som", "continua").unwrap();
        assert!(std::fs::read_to_string(path(&dir)).unwrap().ends_with("[som] continua\n"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn travamento_avisa_uma_vez_e_diz_quando_volta() {
        let mut w = Watch::default();
        let s = Duration::from_secs;
        assert_eq!(w.check("a tela", s(5), s(15)), None);
        assert_eq!(w.check("a tela", s(20), s(15)).unwrap(), "a tela parou de responder há 20 s");
        assert_eq!(w.check("a tela", s(25), s(15)), None);
        assert_eq!(w.check("a tela", s(1), s(15)).unwrap(), "a tela voltou a responder");
    }

    #[test]
    fn mede_a_propria_memoria() {
        let all = usage();
        assert!(all.values().any(|(mb, handles, n)| *mb > 0 && *handles > 0 && *n > 0), "{all:?}");
    }
}
