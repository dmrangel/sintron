//! Janela de reprodução: o Spotify recusa a licença Widevine do WebView2 do Tauri (Spike A), então o
//! Web Playback SDK roda numa página local aberta no Edge em modo --app, com perfil próprio.
//!
//! - Servidor local (127.0.0.1:PLAYER_PORT): serve a página do player, entrega o token (/token) e
//!   recebe o estado do SDK (/state) e logs (/log), repassados à UI como eventos Tauri.
//! - Edge: flags validadas no ram_bench.py (403 -> ~213 MB), preso a um Job Object (procjob.rs):
//!   ao fechar (ou travar) o Sintron, o Edge do player morre junto.

use crate::config;
use crate::AppState;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use crate::dsp::extras::percent_to_db;
use crate::route;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub const PLAYER_PORT: u16 = 8891;
/// O Spotify não achou o nosso dispositivo (player fechou ou ainda está voltando).
pub const GONE: &str = "o player ainda não está pronto; tente de novo em alguns segundos";

/// Mensagem para uma resposta de erro dos comandos `/me/player`.
pub fn http_error(status: u16, resp: &Value) -> String {
    match status {
        404 => GONE.into(),
        _ => format!("Spotify respondeu HTTP {status} {}", resp["error"]["message"].as_str().unwrap_or("")),
    }
}
// O nome do dispositivo ("Sintron") fica na página do player.
const PAGE: &str = include_str!("../player/player.html");

const EDGE_FLAGS: &[&str] = &[
    "--autoplay-policy=no-user-gesture-required",
    "--no-first-run",
    "--no-default-browser-check",
    "--hide-crash-restore-bubble",
    // Fora da tela: o player não precisa ser visto (a UI é o Tauri).
    "--window-position=-32000,-32000",
    "--window-size=480,360",
    // Fora da tela a página fica "hidden" e o SDK não começava a tocar (17/11/2026): impedir que o
    // Edge suspenda/estrangule janelas ocultas.
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling",
    // Não usar --disable-component-update: ele desliga o Widevine inteiro (initialization_error).
    // HardwareMediaKeyHandling: quem responde às teclas de mídia é o Sintron (desktop.rs), não o Edge.
    // Economia de RAM (ram_bench.py, 17/11/2026).
    "--disable-gpu",
    "--disable-gpu-compositing",
    "--disable-software-rasterizer",
    "--disable-extensions",
    "--disable-sync",
    "--disable-default-apps",
    "--disable-breakpad",
    "--no-pings",
    "--disable-site-isolation-trials",
    "--disable-features=Translate,msEdgeShopping,msWalletCheckout,msEdgeSidebarV2,msEdgeCollections,msEdgeFeaturesSearchIndexer,IsolateOrigins,site-per-process,CalculateNativeWinOcclusion,HardwareMediaKeyHandling",
];

fn edge_path() -> Option<PathBuf> {
    // Só para teste: spikes/fase0/sdk/player_window_test.py aponta para um lançador que abre o Edge e sai.
    if let Some(p) = std::env::var_os("SINTRON_EDGE") {
        return Some(PathBuf::from(p));
    }
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.exists())
}

pub type Edge = crate::procjob::Managed;

/// Para onde vai o som do player. No cabo, quem faz o volume é o CamillaDSP e o SDK fica cheio. Fora dele (sem o
/// VB-CABLE, ou nos instantes até o Windows trocar a saída), o volume tem de ser o do próprio SDK.
#[derive(Default)]
pub struct Sound {
    on_cable: AtomicBool,
    /// Pedidos da página à espera de uma mudança (GET /volume).
    waiting: Mutex<Vec<tiny_http::Request>>,
}

/// O que a página recebe: volume do SDK (0–1) e se o som já está no cabo.
fn page_volume(on_cable: bool, percent: f64) -> String {
    let gain = if on_cable { 1.0 } else { 10f64.powf(percent_to_db(percent) / 20.0) };
    format!("{gain:.4}-{}", on_cable as u8)
}

fn current_volume(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let percent = state.dsp.settings.lock().unwrap().volume;
    page_volume(state.sound.on_cable.load(Ordering::SeqCst), percent)
}

/// Avisa a página do player que o volume mudou.
pub fn push_volume(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut waiting = state.sound.waiting.lock().unwrap();
    let now = current_volume(app);
    for req in waiting.drain(..) {
        respond(req, 200, now.clone(), "text/plain");
    }
}

/// Mantém o Edge do player no cabo. Devolve true quando já está lá (ou não há o que fazer).
fn route_edge(app: &AppHandle, pids: &[u32], problem: &mut Option<String>) -> bool {
    let sound = &app.state::<AppState>().sound;
    let was = sound.on_cable.load(Ordering::SeqCst);
    let (now, error) = match (route::has_cable(), was) {
        (false, _) => (false, None),
        (true, was) => match route::EDGE.to_cable(pids) {
            // Sem áudio aberto o Windows não responde: vale o que já se sabia.
            Ok(there) => (there || was, None),
            // Não deu para mudar: vale a escolha feita à mão no Mixer de volume, como antes.
            Err(e) => (true, Some(e)),
        },
    };
    if error != *problem {
        if let Some(e) = &error {
            log_line(app, e);
        }
        *problem = error;
    }
    if now != was {
        sound.on_cable.store(now, Ordering::SeqCst);
        push_volume(app);
        log_line(app, if now { "som do player no cabo" } else { "som do player direto na saída (sem o VB-CABLE)" });
    }
    now
}

/// Esconde toda janela visível dos processos dados: fora da tela, sem botão na barra nem Alt+Tab. Ela
/// continua "mostrada", então a reprodução não muda. Devolve quantas existem (0 = player sem janela).
#[cfg(windows)]
fn hide_windows(pids: &[u32]) -> usize {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn visit(hwnd: HWND, ctx: LPARAM) -> BOOL {
        let (pids, count) = &mut *(ctx as *mut (&[u32], usize));
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if !pids.contains(&owner) || IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        *count += 1;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let tool = (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        // As coordenadas podem voltar escaladas pelo DPI: -32000 vira -26214 em 125%.
        let on_screen = r.left > -10000 && r.top > -10000;
        if tool != ex || on_screen {
            // O botão da barra só some depois de esconder e mostrar de novo.
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, tool);
            SetWindowPos(hwnd, std::ptr::null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        1
    }
    let mut ctx = (pids, 0usize);
    unsafe { EnumWindows(Some(visit), &mut ctx as *mut _ as LPARAM) };
    ctx.1
}

/// Decide se o player caiu. Só o processo que abrimos encerrar não basta: o Edge pode passar o trabalho
/// para outro do mesmo job (hipótese para o reinício em laço de 23/12/2026; o log diz qual foi o caso).
/// Caiu quando não sobra processo, quando a janela que existia sumiu ou quando nenhuma apareceu em 20 s.
#[derive(Default)]
struct Watch {
    had_window: bool,
    missing: u32,
}

impl Watch {
    fn died(&mut self, processes: usize, windows: usize, age_secs: u64) -> bool {
        if windows > 0 {
            (self.had_window, self.missing) = (true, 0);
            return false;
        }
        self.missing += 1;
        processes == 0 || (self.had_window && self.missing >= 4) || (!self.had_window && age_secs >= 20)
    }
}

/// Vigia o Edge do player enquanto o app estiver aberto: mantém as janelas escondidas e, se ele fechar
/// sem o app ter pedido, avisa a UI e reabre (com espera crescente, para não insistir em laço).
#[cfg(windows)]
pub fn supervise(app: AppHandle) {
    use std::time::{Duration, Instant};
    std::thread::spawn(move || {
        let mut backoff = Duration::from_secs(1);
        let (mut opened, mut last, mut watch) = (Instant::now(), 0, Watch::default());
        let mut exit_logged = false;
        let (mut routed, mut checked, mut problem) = (false, Instant::now(), None);
        let (mut retry_at, mut told, mut returned) = (Instant::now() + Duration::from_secs(5), String::new(), Instant::now());
        loop {
            let state = app.state::<AppState>();
            let (mut open, mut died) = (false, false);
            {
                // Quem fecha de propósito (sair do app ou da conta) esvazia o slot; aí não há o que vigiar.
                let mut slot = state.edge.lock().unwrap();
                if let Some(e) = slot.as_mut() {
                    if e.child.id() != last {
                        exit_logged = false;
                        (opened, last, watch) = (Instant::now(), e.child.id(), Watch::default());
                        routed = false;
                    }
                    let pids = e.pids();
                    let windows = hide_windows(&pids);
                    died = watch.died(pids.len(), windows, opened.elapsed().as_secs());
                    open = !died;
                    let exit = e.child.try_wait().ok().flatten();
                    if died || (exit.is_some() && !exit_logged) {
                        exit_logged = true;
                        let exit = exit.map_or("ainda aberto".into(), |c| format!("saiu ({c})"));
                        log_line(&app, &format!(
                            "processo inicial do Edge {exit} após {} ms; {} processos e {windows} janelas no job",
                            opened.elapsed().as_millis(), pids.len()));
                    }
                }
                if died {
                    slot.take();
                }
            }
            // Até acertar, a cada volta; depois, de vez em quando (o cabo pode ser instalado ou a escolha, desfeita).
            if open && (!routed || checked.elapsed() > Duration::from_secs(2)) {
                // Com o slot preso: `stop_edge` devolve a saída e não pode ser desfeito aqui.
                let slot = state.edge.lock().unwrap();
                if let Some(e) = slot.as_ref() {
                    (routed, checked) = (route_edge(&app, &e.pids(), &mut problem), Instant::now());
                }
            }
            if open && opened.elapsed() > Duration::from_secs(60) {
                backoff = Duration::from_secs(1);
            }
            if died {
                *state.device_id.lock().unwrap() = None;
                crate::desktop::on_state(&app, &Value::Null);
                let _ = app.emit("player-state", json!({ "device_id": null, "ready": false, "active": false, "paused": true,
                    "position": 0, "duration": 0, "ts": 0, "shuffle": false, "repeat": 0, "track": null }));
                log_line(&app, &format!("o Edge do player fechou; reabrindo em {} s", backoff.as_secs()));
                retry_at = Instant::now() + backoff;
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
            // Fechado com a conta conectada: abre, e insiste se não der (o Edge pode estar se atualizando).
            if !open && Instant::now() >= retry_at {
                retry_at = Instant::now() + backoff.max(Duration::from_secs(2));
                if state.spotify.logged_in() && state.client_id().is_some() {
                    match ensure_edge(&app) {
                        Ok(()) => told.clear(),
                        Err(e) if e != told => {
                            log_line(&app, &format!("Edge: {e}"));
                            let _ = app.emit("notice", &e);
                            told = e;
                        }
                        Err(_) => {}
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(60));
                }
            }
            // O player fechou sem dar tempo de devolver a saída: o Edge do usuário ficaria mudo.
            if !open && returned.elapsed() > Duration::from_secs(2) {
                returned = Instant::now();
                let slot = state.edge.lock().unwrap();
                if slot.is_none() && route::EDGE.pending() {
                    route::EDGE.restore(&route::pids_of("msedge.exe"));
                }
            }
            // Mais atento logo após abrir, que é quando o Edge cria janelas.
            let fresh = open && opened.elapsed() < Duration::from_secs(20);
            std::thread::sleep(Duration::from_millis(if fresh { 100 } else { 500 }));
        }
    });
}

/// O Edge baixa sozinho um Widevine mais novo para `<perfil>\WidevineCdm` (4.10.3112.0 em
/// 17/11/2026) e o servidor de licença do Spotify responde 403 para ele (faixas pulando); o embutido
/// no Edge (4.10.3050.1) funciona. Remove a pasta baixada e põe um ARQUIVO vazio com o mesmo nome:
/// o component updater não consegue instalar e o Edge segue com o embutido.
fn pin_bundled_widevine(profile: &std::path::Path, log: impl Fn(&str)) {
    let p = profile.join("WidevineCdm");
    if p.is_dir() {
        match std::fs::remove_dir_all(&p) {
            Ok(()) => log("Widevine baixado no perfil removido (usando o embutido no Edge)"),
            Err(e) => log(&format!("não removi {}: {e}", p.display())),
        }
    }
    if !p.exists() {
        let _ = std::fs::create_dir_all(profile);
        if let Err(e) = std::fs::write(&p, b"") {
            log(&format!("não criei o bloqueio do Widevine: {e}"));
        }
    }
}

/// Abre o Edge do player se ainda não estiver aberto (precisa estar logado: a página pede o token).
pub fn ensure_edge(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if crate::appmode::on(app) || route::closing() {
        return Ok(());
    }
    // Sem o servidor, o Edge abriria numa página de erro e ficaria nela.
    if !SERVING.load(Ordering::SeqCst) {
        return Err(PORT_BUSY.into());
    }
    let mut slot = state.edge.lock().unwrap();
    if slot.as_ref().is_some_and(|e| !e.pids().is_empty()) {
        return Ok(());
    }
    let exe = edge_path().ok_or("Microsoft Edge não encontrado")?;
    let profile = config::local_dir().join("edge-profile");
    pin_bundled_widevine(&profile, |m| log_line(app, m));
    let mut cmd = Command::new(exe);
    cmd.arg(format!("--app=http://127.0.0.1:{PLAYER_PORT}/"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(EDGE_FLAGS);
    // Diagnóstico: SINTRON_EDGE_DEBUG=1 liga o DevTools em 9223 (spikes/fase0/sdk/cdp_watch.py 9223).
    if std::env::var_os("SINTRON_EDGE_DEBUG").is_some() {
        cmd.arg("--remote-debugging-port=9223");
    }
    let edge = Edge::spawn(&mut cmd).map_err(|e| format!("não abri o Edge: {e}"))?;
    *slot = Some(edge);
    log_line(app, "Edge do player aberto");
    Ok(())
}

pub fn stop_edge(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut slot = state.edge.lock().unwrap();
    // Com o Edge ainda aberto (o Windows só conhece processo vivo) e logo antes de fechá-lo, para o som não escapar.
    if let Some(e) = slot.as_ref() {
        route::EDGE.restore(&e.pids());
    }
    slot.take();
    state.sound.on_cable.store(false, Ordering::SeqCst);
}

pub fn log_line(app: &AppHandle, msg: &str) {
    let dir = config::local_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("player.log");
    // Cresceu demais: recomeça (o histórico está no registro, logbook.rs).
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::remove_file(&file);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "[{}] {msg}", config::now_secs());
    }
    crate::logbook::write("player", msg);
    let _ = app.emit("player-log", msg);
}

fn respond(req: tiny_http::Request, code: u16, body: impl Into<Vec<u8>>, ctype: &str) {
    let resp = tiny_http::Response::from_data(body.into())
        .with_status_code(code)
        .with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap())
        .with_header(tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap());
    let _ = req.respond(resp);
}

static SERVING: AtomicBool = AtomicBool::new(false);
const PORT_BUSY: &str = "outro programa está usando a porta 8891, de que o player precisa: feche-o ou reinicie o computador";

/// Sobe o servidor local do player numa thread própria.
/// Com a porta ocupada por outro programa o app abre do mesmo jeito (o modo sem Premium nem precisa dela) e tenta de novo.
pub fn start_server(app: AppHandle) {
    let bind = || tiny_http::Server::http(("127.0.0.1", PLAYER_PORT));
    let first = bind();
    SERVING.store(first.is_ok(), Ordering::SeqCst);
    if let Err(e) = &first {
        log_line(&app, &format!("{PORT_BUSY} ({e})"));
    }
    std::thread::spawn(move || {
        let mut server = first;
        while server.is_err() {
            std::thread::sleep(std::time::Duration::from_secs(3));
            server = bind();
        }
        let Ok(server) = server else { return };
        SERVING.store(true, Ordering::SeqCst);
        for mut req in server.incoming_requests() {
            let path = req.url().split('?').next().unwrap_or("").to_owned();
            match (req.method().as_str(), path.as_str()) {
                ("GET", "/") => respond(req, 200, PAGE, "text/html; charset=utf-8"),
                ("GET", "/token") => {
                    let state = app.state::<AppState>();
                    let cid = state.client_id();
                    match cid.ok_or_else(|| "sem Client ID".to_string()).and_then(|c| state.spotify.access_token(&c, 300)) {
                        Ok(t) => respond(req, 200, t, "text/plain"),
                        Err(e) => respond(req, 503, e, "text/plain; charset=utf-8"),
                    }
                }
                // Fica esperando até o volume ser diferente do que a página já tem.
                ("GET", "/volume") => {
                    let have = req.url().split_once("have=").map(|(_, v)| v.to_owned());
                    let state = app.state::<AppState>();
                    let mut waiting = state.sound.waiting.lock().unwrap();
                    let now = current_volume(&app);
                    if have.as_deref() == Some(&now) {
                        waiting.push(req);
                    } else {
                        drop(waiting);
                        respond(req, 200, now, "text/plain");
                    }
                }
                ("POST", "/state") => {
                    let mut body = String::new();
                    let _ = req.as_reader().read_to_string(&mut body);
                    if let Ok(v) = serde_json::from_str::<Value>(&body) {
                        let state = app.state::<AppState>();
                        if let Some(id) = v["device_id"].as_str() {
                            *state.device_id.lock().unwrap() = Some(id.to_owned());
                        }
                        if v["ready"] == Value::Bool(false) {
                            *state.device_id.lock().unwrap() = None;
                        }
                        crate::desktop::on_state(&app, &v);
                        let _ = app.emit("player-state", v);
                    }
                    respond(req, 204, Vec::new(), "text/plain");
                }
                ("POST", "/log") => {
                    let mut body = String::new();
                    let _ = req.as_reader().read_to_string(&mut body);
                    log_line(&app, &body);
                    respond(req, 204, Vec::new(), "text/plain");
                }
                _ => respond(req, 404, Vec::new(), "text/plain"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 23/12/2026: com o player fechado, a UI mostrava "HTTP 404 Device not found".
    #[test]
    fn player_sumido_tem_mensagem_clara() {
        let v = json!({ "error": { "status": 404, "message": "Device not found" } });
        assert_eq!(http_error(404, &v), GONE);
        assert_eq!(http_error(500, &json!({ "error": { "message": "x" } })), "Spotify respondeu HTTP 500 x");
    }

    /// 17/11/2026: o Widevine baixado pelo Edge leva 403 na licença e as faixas pulam.
    #[test]
    fn widevine_baixado_e_bloqueado() {
        let profile = std::env::temp_dir().join(format!("sintron_wv_{}", std::process::id()));
        let wv = profile.join("WidevineCdm");
        std::fs::create_dir_all(wv.join("4.10.3112.0")).unwrap();
        pin_bundled_widevine(&profile, |_| ());
        assert!(wv.is_file(), "a pasta baixada vira um arquivo, que o Edge não consegue substituir");
        pin_bundled_widevine(&profile, |_| ());
        assert!(wv.is_file());
        std::fs::remove_dir_all(&profile).unwrap();
    }

    /// Sem as primeiras a música não começa com a janela escondida; a última desliga o Widevine inteiro.
    #[test]
    fn flags_do_edge() {
        for f in ["--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding", "--window-position=-32000,-32000"] {
            assert!(EDGE_FLAGS.contains(&f), "{f}");
        }
        assert!(!EDGE_FLAGS.contains(&"--disable-component-update"));
        // 23/12/2026: o Edge escondido aparecia no Windows como o dono da mídia ("MSEdge.127.0.0.1").
        // O Chromium só considera o último --disable-features: tudo tem de ficar num só.
        let off: Vec<_> = EDGE_FLAGS.iter().filter(|f| f.starts_with("--disable-features=")).collect();
        assert!(off.len() == 1 && off[0].contains("HardwareMediaKeyHandling"));
    }

    /// Fora do cabo o CamillaDSP não faz o volume: sem isto a música sairia sempre no máximo.
    #[test]
    fn volume_fora_do_cabo_e_o_do_player() {
        assert_eq!(page_volume(true, 30.0), "1.0000-1");
        assert_eq!(page_volume(false, 100.0), "1.0000-0");
        assert_eq!(page_volume(false, 50.0), "0.2500-0");
        assert_eq!(page_volume(false, 0.0), "0.0000-0");
        // A página põe esse volume antes de tocar e abre o áudio (mudo) para o Windows poder trocar a saída.
        assert!(PAGE.contains("/volume?have=") && PAGE.contains("new AudioContext()") && !PAGE.contains("setVolume(1.0)"));
    }

    #[test]
    fn troca_de_processo_nao_e_queda() {
        let mut w = Watch::default();
        assert!(!w.died(3, 0, 1), "abrindo, ainda sem janela");
        assert!(!w.died(8, 1, 2));
        // Uma falha curta ao listar janelas não derruba o player.
        assert!(!w.died(8, 0, 30) && !w.died(8, 1, 31));
        // Janela fechada com processos sobrando: caiu depois de 4 checagens.
        assert!((0..3).all(|_| !w.died(8, 0, 40)) && w.died(8, 0, 40));
    }

    #[test]
    fn quedas() {
        assert!(Watch::default().died(0, 0, 1), "nenhum processo");
        assert!(Watch::default().died(5, 0, 20), "nunca mostrou janela");
    }
}
