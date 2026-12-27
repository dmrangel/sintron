//! Integração com o Windows (Fase 4): teclas de mídia, bandeja, atalhos globais e abrir com o Windows.
//! Tudo funciona com a janela escondida, então nada aqui depende da UI.

use crate::config::{self, Shortcuts};
use crate::{commands, player, AppState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Abre só na bandeja (usado ao iniciar com o Windows).
pub const HIDDEN: &str = "--bandeja";
/// Encerra o Sintron que estiver aberto.
pub const QUIT: &str = "--sair";
const TRAY: &str = "principal";

/// O que está tocando, como a página do SDK informou por último.
#[derive(Debug, Clone, Default, PartialEq)]
struct Now {
    uri: String,
    name: String,
    artists: String,
    album: String,
    image: Option<String>,
    paused: bool,
    position: u64,
    duration: u64,
    ts: u64,
}

impl Now {
    fn read(v: &Value) -> Option<Self> {
        let t = v["track"].as_object()?;
        let s = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(Self {
            uri: s("uri"),
            name: s("name"),
            artists: s("artists"),
            album: s("album"),
            image: t.get("image").and_then(Value::as_str).map(str::to_owned),
            paused: v["paused"].as_bool().unwrap_or(true),
            position: v["position"].as_u64().unwrap_or(0),
            duration: v["duration"].as_u64().unwrap_or(0),
            ts: v["ts"].as_u64().unwrap_or(0),
        })
    }

    fn position_at(&self, now: u64) -> u64 {
        let run = if self.paused { 0 } else { now.saturating_sub(self.ts) };
        (self.position + run).min(self.duration)
    }

    /// O Windows conta o tempo sozinho: só interessa trocar de faixa, pausar, pular ou, a cada 5 s, acertar.
    fn outdated(&self, shown: &Self) -> bool {
        self.uri != shown.uri
            || self.paused != shown.paused
            || self.position.abs_diff(shown.position_at(self.ts)) > 1500
            || self.ts.saturating_sub(shown.ts) >= 5000
    }
}

#[derive(Default)]
pub struct Desktop {
    media: Mutex<Option<MediaControls>>,
    now: Mutex<Option<Now>>,
    /// Último estado mandado ao Windows.
    shown: Mutex<Option<Now>>,
    /// Atalhos que o Windows recusou, por ação.
    errors: Mutex<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    Seek(u64),
    SeekBy(i64),
    Volume(f64),
    Show,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Depois de 3 s volta ao começo da música; antes disso, vai para a anterior (igual ao botão da UI).
fn previous_restarts(position: u64) -> bool {
    position > 3000
}

pub fn run(app: &AppHandle, action: Action) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = perform(&app, action).await {
            player::log_line(&app, &format!("tecla ou atalho: {e}"));
            let _ = app.emit("notice", e);
        }
    });
}

async fn perform(app: &AppHandle, action: Action) -> Result<(), String> {
    match action {
        Action::Show => {
            show(app);
            return Ok(());
        }
        Action::Volume(step) => {
            let app = app.clone();
            return tauri::async_runtime::spawn_blocking(move || {
                let dsp = &app.state::<AppState>().dsp;
                let volume = (dsp.settings.lock().unwrap().volume + step).clamp(0.0, 100.0);
                crate::dsp_commands::set_volume(&app, volume)?;
                let _ = app.emit("volume", volume);
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())?;
        }
        _ => {}
    }
    // Sem música carregada não há o que controlar.
    let Some(now) = app.state::<AppState>().desktop.now.lock().unwrap().clone() else { return Ok(()) };
    let position = now.position_at(now_ms());
    let app = app.clone();
    match action {
        Action::Toggle if now.paused => commands::resume(app).await,
        Action::Play if now.paused => commands::resume(app).await,
        Action::Toggle | Action::Pause if !now.paused => commands::pause(app).await,
        Action::Next => commands::next(app).await,
        Action::Previous if previous_restarts(position) => commands::seek(app, 0).await,
        Action::Previous => commands::prev(app).await,
        Action::Seek(to) => commands::seek(app, to.min(now.duration)).await,
        Action::SeekBy(ms) => commands::seek(app, position.saturating_add_signed(ms).min(now.duration)).await,
        _ => Ok(()),
    }
}

fn media_action(e: MediaControlEvent) -> Option<Action> {
    let sign = |d: SeekDirection| if d == SeekDirection::Forward { 1 } else { -1 };
    Some(match e {
        MediaControlEvent::Play => Action::Play,
        MediaControlEvent::Pause | MediaControlEvent::Stop => Action::Pause,
        MediaControlEvent::Toggle => Action::Toggle,
        MediaControlEvent::Next => Action::Next,
        MediaControlEvent::Previous => Action::Previous,
        MediaControlEvent::SetPosition(p) => Action::Seek(p.0.as_millis() as u64),
        MediaControlEvent::Seek(d) => Action::SeekBy(10_000 * sign(d)),
        MediaControlEvent::SeekBy(d, t) => Action::SeekBy(t.as_millis() as i64 * sign(d)),
        _ => return None,
    })
}

/// Estado novo do player (ou `Value::Null` se ele fechou): atualiza o painel de mídia e a dica da bandeja.
pub fn on_state(app: &AppHandle, v: &Value) {
    let d = &app.state::<AppState>().desktop;
    let now = Now::read(v);
    *d.now.lock().unwrap() = now.clone();
    let mut shown = d.shown.lock().unwrap();
    let changed = match (&now, &*shown) {
        (Some(n), Some(s)) => n.outdated(s),
        (None, None) => false,
        _ => true,
    };
    if !changed {
        return;
    }
    let new_track = now.as_ref().map(|n| &n.uri) != shown.as_ref().map(|n| &n.uri);
    if let Some(m) = d.media.lock().unwrap().as_mut() {
        // No modo sem Premium o aplicativo do Spotify já aparece no Windows: não mostrar a música duas vezes.
        let mine = now.as_ref().filter(|_| !crate::appmode::on(app));
        if let Err(e) = publish(m, mine, new_track) {
            player::log_line(app, &format!("controles de mídia do Windows: {e}"));
        }
    }
    *shown = now.clone();
    // A bandeja espera a thread da janela, que pode estar aqui dentro querendo `shown`: solta antes.
    drop(shown);
    if new_track {
        if let Some(t) = app.tray_by_id(TRAY) {
            let _ = t.set_tooltip(Some(tooltip(now.as_ref())));
        }
    }
}

fn publish(m: &mut MediaControls, now: Option<&Now>, new_track: bool) -> Result<(), souvlaki::Error> {
    let Some(n) = now else { return m.set_playback(MediaPlayback::Stopped) };
    if new_track {
        m.set_metadata(MediaMetadata {
            title: Some(&n.name),
            artist: Some(&n.artists),
            album: Some(&n.album),
            cover_url: n.image.as_deref(),
            duration: Some(Duration::from_millis(n.duration)),
        })?;
    }
    let progress = Some(MediaPosition(Duration::from_millis(n.position)));
    m.set_playback(if n.paused { MediaPlayback::Paused { progress } } else { MediaPlayback::Playing { progress } })
}

/// O Windows corta a dica da bandeja em 127 caracteres.
fn tooltip(now: Option<&Now>) -> String {
    let text = now.map_or("Sintron".into(), |n| format!("{}\n{}", n.name, n.artists));
    text.chars().take(120).collect()
}

/// Texto curto copiado (até 100 letras). Só é lido quando a tela de entrada pede.
pub fn clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let data = GetClipboardData(CF_UNICODETEXT);
        let text = if data.is_null() { std::ptr::null() } else { GlobalLock(data) as *const u16 };
        let found = (!text.is_null()).then(|| {
            let all = std::slice::from_raw_parts(text, (GlobalSize(data) / 2).min(101));
            let len = all.iter().position(|c| *c == 0);
            GlobalUnlock(data);
            len.map(|n| String::from_utf16_lossy(&all[..n]))
        });
        CloseClipboard();
        found.flatten()
    }
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Aberto de novo com o Sintron já rodando: mostra a janela, ou encerra se pedirem.
pub fn second_instance(app: &AppHandle, args: &[String]) {
    if args.iter().any(|a| a == QUIT) {
        app.exit(0);
    } else if !args.iter().any(|a| a == HIDDEN) {
        show(app);
    }
}

/// Fechar a janela só esconde, a não ser que o usuário prefira encerrar. Devolve true se escondeu.
pub fn hide_on_close(window: &tauri::Window) -> bool {
    let quit = window.state::<AppState>().config.lock().unwrap().quit_on_close;
    !quit && window.hide().is_ok()
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let line = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &item("abrir", "Abrir o Sintron")?,
            &line()?,
            &item("tocar", "Tocar ou pausar")?,
            &item("proxima", "Próxima")?,
            &item("anterior", "Anterior")?,
            &line()?,
            &item("sair", "Sair")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Sintron")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "abrir" => show(app),
            "tocar" => run(app, Action::Toggle),
            "proxima" => run(app, Action::Next),
            "anterior" => run(app, Action::Previous),
            "sair" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    if let Err(e) = start_media(app) {
        player::log_line(app, &format!("controles de mídia do Windows: {e}"));
    }
    register(app);
    if !std::env::args().any(|a| a == HIDDEN) {
        show(app);
    }
    Ok(())
}

fn start_media(app: &AppHandle) -> Result<(), String> {
    let hwnd = app.get_webview_window("main").ok_or("sem janela")?.hwnd().map_err(|e| e.to_string())?;
    let config = PlatformConfig { dbus_name: "sintron", display_name: "Sintron", hwnd: Some(hwnd.0 as *mut _) };
    let mut m = MediaControls::new(config).map_err(|e| e.to_string())?;
    let handle = app.clone();
    m.attach(move |e| {
        if let Some(a) = media_action(e) {
            run(&handle, a);
        }
    })
    .map_err(|e| e.to_string())?;
    *app.state::<AppState>().desktop.media.lock().unwrap() = Some(m);
    Ok(())
}

// ---- Atalhos globais ----

fn action_of(name: &str) -> Option<Action> {
    Some(match name {
        "toggle" => Action::Toggle,
        "next" => Action::Next,
        "previous" => Action::Previous,
        "volume_up" => Action::Volume(5.0),
        "volume_down" => Action::Volume(-5.0),
        "show" => Action::Show,
        _ => return None,
    })
}

/// Um atalho global tira a tecla de todos os programas: sem Ctrl, Alt ou Win não vale.
fn check_shortcut(keys: &str) -> Result<(), String> {
    let strong = keys.split('+').any(|k| matches!(k, "Ctrl" | "Alt" | "Super"));
    if !strong {
        return Err("use Ctrl, Alt ou Win junto".into());
    }
    keys.parse::<tauri_plugin_global_shortcut::Shortcut>().map(|_| ()).map_err(|_| "tecla não aceita".into())
}

/// Registra os atalhos ligados e guarda os que o Windows recusar.
fn register(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Shortcuts { enabled, keys } = state.config.lock().unwrap().shortcuts.clone();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = BTreeMap::new();
    for (name, keys) in keys.iter().filter(|(_, k)| enabled && !k.is_empty()) {
        let Some(action) = action_of(name) else { continue };
        let result = check_shortcut(keys).and_then(|_| {
            gs.on_shortcut(keys.as_str(), move |app, _, e| {
                if e.state() == ShortcutState::Pressed {
                    run(app, action);
                }
            })
            .map_err(|_| "já está em uso".into())
        });
        if let Err(e) = result {
            errors.insert(name.clone(), e);
        }
    }
    *state.desktop.errors.lock().unwrap() = errors;
}

// ---- Configurações ----

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    quit_on_close: bool,
    autostart: bool,
    shortcuts: Shortcuts,
    #[serde(default)]
    errors: BTreeMap<String, String>,
}

#[tauri::command]
pub async fn desktop_get(app: AppHandle) -> Settings {
    let state = app.state::<AppState>();
    let cfg = state.config.lock().unwrap().clone();
    let errors = state.desktop.errors.lock().unwrap().clone();
    Settings { quit_on_close: cfg.quit_on_close, autostart: app.autolaunch().is_enabled().unwrap_or(false), shortcuts: cfg.shortcuts, errors }
}

#[tauri::command]
pub async fn desktop_set(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let r = save(&app, settings);
    // Mesmo sem salvar: quem gravava um atalho novo soltou todos.
    register(&app);
    r?;
    Ok(desktop_get(app).await)
}

fn save(app: &AppHandle, settings: Settings) -> Result<(), String> {
    let auto = app.autolaunch();
    if auto.is_enabled().unwrap_or(false) != settings.autostart {
        let r = if settings.autostart { auto.enable() } else { auto.disable() };
        r.map_err(|e| format!("não mudei a abertura com o Windows: {e}"))?;
    }
    {
        let state = app.state::<AppState>();
        let mut cfg = state.config.lock().unwrap();
        cfg.quit_on_close = settings.quit_on_close;
        cfg.shortcuts = settings.shortcuts;
        config::save_config(&cfg)?;
    }
    Ok(())
}

/// Solta os atalhos enquanto o usuário grava um novo: senão o Windows os engoliria.
#[tauri::command]
pub async fn desktop_recording(app: AppHandle, on: bool) {
    if on {
        let _ = app.global_shortcut().unregister_all();
    } else {
        register(&app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(uri: &str, paused: bool, position: u64, ts: u64) -> Now {
        Now::read(&json!({ "paused": paused, "position": position, "duration": 100_000, "ts": ts,
            "track": { "uri": uri, "name": "Halo", "artists": "Beyoncé", "album": null, "image": null } }))
        .unwrap()
    }

    #[test]
    fn sem_musica() {
        assert!(Now::read(&json!({ "track": null, "paused": true })).is_none());
        assert!(Now::read(&Value::Null).is_none());
        assert_eq!(tooltip(None), "Sintron");
    }

    #[test]
    fn posicao_corre_so_tocando() {
        assert_eq!(state("a", false, 1000, 50).position_at(2050), 3000);
        assert_eq!(state("a", true, 1000, 50).position_at(2050), 1000);
        assert_eq!(state("a", false, 99_000, 0).position_at(60_000), 100_000);
        assert!(!previous_restarts(3000) && previous_restarts(3001));
    }

    #[test]
    fn so_avisa_o_windows_quando_muda() {
        let shown = state("a", false, 10_000, 1000);
        assert!(!state("a", false, 11_000, 2000).outdated(&shown), "o tempo passou normalmente");
        assert!(state("a", false, 60_000, 2000).outdated(&shown), "pulou na música");
        assert!(state("a", true, 11_000, 2000).outdated(&shown), "pausou");
        assert!(state("b", false, 0, 2000).outdated(&shown), "outra música");
        assert!(state("a", false, 15_000, 6000).outdated(&shown), "acerto a cada 5 s");
    }

    #[test]
    fn dica_cabe_no_limite_do_windows() {
        let mut n = state("a", false, 0, 0);
        n.name = "é".repeat(300);
        assert!(tooltip(Some(&n)).chars().count() < 128);
    }

    #[test]
    fn teclas_de_midia() {
        assert_eq!(media_action(MediaControlEvent::Next), Some(Action::Next));
        assert_eq!(media_action(MediaControlEvent::Stop), Some(Action::Pause));
        assert_eq!(media_action(MediaControlEvent::Seek(SeekDirection::Backward)), Some(Action::SeekBy(-10_000)));
        assert_eq!(media_action(MediaControlEvent::Quit), None);
    }

    #[test]
    fn atalhos_padrao_valem_e_vem_desligados() {
        let s = Shortcuts::default();
        assert!(!s.enabled);
        for (name, keys) in &s.keys {
            assert!(action_of(name).is_some(), "{name}");
            assert_eq!(check_shortcut(keys), Ok(()), "{name}: {keys}");
        }
        assert!(check_shortcut("KeyA").is_err() && check_shortcut("Shift+KeyA").is_err(), "tiraria a letra de todos os programas");
        assert!(check_shortcut("Ctrl+Nada").is_err());
    }
}
