//! Modo sem Premium: quem toca é o aplicativo oficial do Spotify (com os anúncios dele, que passam como vêm).
//! O Sintron leva o som dele para o cabo (route.rs), equaliza e lê e controla a faixa
//! pelos controles de mídia do Windows, como as teclas do teclado. Não usa login nem Web API.

use crate::{desktop, route, AppState};
use base64::Engine;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};

pub fn on(app: &AppHandle) -> bool {
    app.state::<AppState>().config.lock().unwrap().app_mode
}

/// "Spotify.exe" (instalador) ou "SpotifyAB.SpotifyMusic_…!Spotify" (loja).
fn is_spotify(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id == "spotify.exe" || id.starts_with("spotifyab.spotifymusic") || id == "spotify"
}

/// Quem conhece os programas que tocam. Um só para o app inteiro: cada pedido novo deixa ~3 KB para trás no Windows,
/// e a cada meio segundo a memória só crescia (medido em 29/12/2026).
static SESSIONS: Mutex<Option<Sessions>> = Mutex::new(None);

fn sessions() -> windows::core::Result<Sessions> {
    let mut kept = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() {
        *kept = Some(Sessions::RequestAsync()?.join()?);
    }
    Ok(kept.clone().unwrap())
}

fn session() -> windows::core::Result<Option<Session>> {
    // Se o serviço do Windows reiniciou, o guardado não vale mais: na próxima leitura pede outro.
    let all = sessions()?.GetSessions().inspect_err(|_| *SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None)?;
    Ok((0..all.Size()?).filter_map(|i| all.GetAt(i).ok()).find(|s| s.SourceAppUserModelId().is_ok_and(|id| is_spotify(&id.to_string()))))
}

/// Datas do Windows: 100 ns desde 1601.
fn unix_ms(ticks: i64) -> i64 {
    ticks / 10_000 - 11_644_473_600_000
}

/// A capa atual e o número dela. A tela a pede uma vez por música: mandada junto do estado, a cada atualização, a
/// memória da tela só crescia, até travar depois de horas (medido em 26/12/2026: 900 MB com 2700 envios de 200 KB).
static COVER: Mutex<(u64, String)> = Mutex::new((0, String::new()));

fn keep_cover(image: String) -> u64 {
    let mut c = COVER.lock().unwrap();
    *c = (c.0 + 1, image);
    c.0
}

#[tauri::command]
pub async fn app_cover(id: u64) -> Option<String> {
    let c = COVER.lock().unwrap();
    (c.0 == id).then(|| c.1.clone())
}

/// A tela perdeu o último estado (abriu depois dele ou trocou de modo): manda de novo.
static AGAIN: AtomicBool = AtomicBool::new(true);
pub fn tell_again() {
    AGAIN.store(true, Ordering::SeqCst);
}

struct Seen {
    state: Value,
    key: String,
    cover: Option<u64>,
    /// Quantas leituras desde a troca de faixa: a capa chega depois do nome.
    age: u32,
}

fn cover(s: &Session) -> windows::core::Result<String> {
    let stream = s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?.min(4_000_000) as u32;
    let buffer = Buffer::Create(size)?;
    let read = stream.ReadAsync(&buffer, size, InputStreamOptions::None)?.join()?;
    let mut bytes = vec![0; read.Length()? as usize];
    DataReader::FromBuffer(&read)?.ReadBytes(&mut bytes)?;
    let kind = stream.ContentType()?.to_string();
    let kind = if kind.starts_with("image/") { kind } else { "image/jpeg".into() };
    Ok(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Mesmo formato que a página do SDK manda (PlayerState em player.ts).
fn state(track: Option<(String, String, String, Option<u64>)>, paused: bool, position: i64, duration: i64, ts: i64, open: bool) -> Value {
    let track = track.filter(|t| !t.0.is_empty()).map(|(name, artists, album, cover)| json!({ "uri": format!("app:{name}|{artists}"), "name": name, "artists": artists, "album": album, "image": null, "cover": cover }));
    json!({ "device_id": null, "ready": open, "active": open, "paused": paused, "position": position.max(0), "duration": duration.max(0),
        "ts": ts, "shuffle": false, "repeat": 0, "track": track, "external": true })
}

fn read(seen: &mut Seen) -> windows::core::Result<Value> {
    let Some(s) = session()? else { return Ok(state(None, true, 0, 0, 0, false)) };
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let (name, artists, album) = (p.Title()?.to_string(), p.Artist()?.to_string(), p.AlbumTitle()?.to_string());
    let key = format!("{name}|{artists}");
    if key != seen.key {
        (seen.key, seen.cover, seen.age) = (key, None, 0);
    }
    seen.age = seen.age.saturating_add(1);
    if matches!(seen.age, 2 | 6) {
        seen.cover = cover(&s).ok().map(keep_cover);
    }
    let t = s.GetTimelineProperties()?;
    let paused = s.GetPlaybackInfo()?.PlaybackStatus()? != Playback::Playing;
    let ms = |d: windows::Foundation::TimeSpan| d.Duration / 10_000;
    Ok(state(Some((name, artists, album, seen.cover)), paused, ms(t.Position()?), ms(t.EndTime()?), unix_ms(t.LastUpdatedTime()?.UniversalTime), true))
}

/// Acompanha o aplicativo enquanto o modo estiver ligado.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let fresh = || Seen { state: Value::Null, key: String::new(), cover: None, age: 0 };
        let mut seen = fresh();
        // Contador de leituras enquanto o modo está ligado; None = desligado.
        let mut ticks: Option<u32> = None;
        let mut problem = None;
        let mut waits = 0u32;
        loop {
            if on(&app) {
                // O Spotify pode abrir ou reabrir a qualquer momento: confere a saída dele a cada 2 s.
                let n = ticks.map_or(0, |n| n.wrapping_add(1));
                ticks = Some(n);
                if n % 4 == 0 {
                    problem = route::SPOTIFY.to_cable(&route::spotify_pids()).err();
                }
                let mut v = read(&mut seen).unwrap_or_else(|_| state(None, true, 0, 0, 0, false));
                v["route_error"] = json!(problem);
                if AGAIN.swap(false, Ordering::SeqCst) || v != seen.state {
                    desktop::on_state(&app, &v);
                    let _ = app.emit("player-state", v.clone());
                    seen.state = v;
                }
            } else {
                // O Spotify pode estar fechado agora, e o Windows só deixa mudar programa aberto: tenta até conseguir.
                let left = ticks.take().is_some();
                waits = if left { 0 } else { waits + 1 };
                if route::SPOTIFY.pending() && waits % 4 == 0 {
                    route::SPOTIFY.restore(&route::spotify_pids());
                }
                seen = fresh();
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

pub enum Order {
    Play,
    Pause,
    Next,
    Previous,
    Seek(u64),
}

/// O aplicativo decide o que aceita (a conta grátis limita pular faixas, por exemplo).
pub fn send(order: Order) -> Result<(), String> {
    let s = session().map_err(|e| e.message())?.ok_or("abra o aplicativo do Spotify e toque algo")?;
    let done = match order {
        Order::Play => s.TryPlayAsync(),
        Order::Pause => s.TryPauseAsync(),
        Order::Next => s.TrySkipNextAsync(),
        Order::Previous => s.TrySkipPreviousAsync(),
        Order::Seek(ms) => s.TryChangePlaybackPositionAsync(ms as i64 * 10_000),
    }
    .and_then(|a| a.join())
    .map_err(|e| e.message())?;
    if done { Ok(()) } else { Err("o Spotify não aceitou agora".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_o_aplicativo_do_spotify() {
        assert!(is_spotify("Spotify.exe") && is_spotify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(!is_spotify("dev.sintron.app") && !is_spotify("MSEdge"));
    }

    #[test]
    fn estado_no_formato_da_tela() {
        assert_eq!(unix_ms(116_444_736_000_000_000), 0);
        assert_eq!(state(Some((String::new(), "x".into(), String::new(), None)), true, 0, 0, 0, true)["track"], Value::Null);
        let v = state(Some(("Halo".into(), "Beyoncé".into(), String::new(), None)), false, 5, 10, 1, true);
        assert_eq!((v["track"]["name"].as_str(), v["paused"].as_bool()), (Some("Halo"), Some(false)));
    }

    /// 26/12/2026: "após 2 horas ou mais de uso, o aplicativo trava".
    #[test]
    fn estado_nao_leva_a_capa() {
        let id = keep_cover("data:image/jpeg;base64,".to_owned() + &"A".repeat(200_000));
        let v = state(Some(("Halo".into(), "Beyoncé".into(), String::new(), Some(id))), false, 5, 10, 1, true);
        assert!(v.to_string().len() < 1000);
        assert_eq!(v["track"]["cover"].as_u64(), Some(id));
        assert!(tauri::async_runtime::block_on(app_cover(id)).is_some_and(|c| c.len() > 200_000));
        assert_eq!(tauri::async_runtime::block_on(app_cover(id + 1)), None);
    }

    /// Só lê o que o Spotify aberto mostra: cargo test spotify_aberto -- --ignored --nocapture
    #[test]
    #[ignore]
    fn spotify_aberto() {
        let mut seen = Seen { state: Value::Null, key: String::new(), cover: None, age: 1 };
        let v = read(&mut seen).unwrap();
        seen.age = 1;
        read(&mut seen).unwrap();
        eprintln!("{v}\ncapa: {:?} letras", seen.cover.map(|_| COVER.lock().unwrap().1.len()));
    }

    fn memory_kb() -> usize {
        use windows_sys::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&m) as u32);
            m.PrivateUsage / 1024
        }
    }

    /// 29/12/2026: 3 KB por leitura, 20 MB por hora. Sozinho, porque mede a memória do processo inteiro:
    /// cargo test leituras_nao_acumulam -- --ignored
    #[test]
    #[ignore]
    fn leituras_nao_acumulam_memoria() {
        let go = |n| (0..n).for_each(|_| drop(session()));
        go(200);
        let before = memory_kb();
        go(2000);
        let grew = memory_kb().saturating_sub(before);
        assert!(grew < 1000, "cresceu {grew} KB em 2000 leituras");
    }

    /// Um programa que "toca" para o Windows, sem som.
    fn fake_player() -> (souvlaki::MediaControls, *mut std::ffi::c_void) {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        let hwnd = unsafe { CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 1, 1, none, none, none, std::ptr::null()) };
        assert!(!hwnd.is_null());
        let mut m = souvlaki::MediaControls::new(souvlaki::PlatformConfig { dbus_name: "teste", display_name: "teste", hwnd: Some(hwnd as *mut _) }).unwrap();
        m.attach(|_| {}).unwrap();
        (m, hwnd)
    }

    fn cpu_secs() -> f64 {
        use windows_sys::Win32::System::Threading::*;
        unsafe {
            let mut t: [windows_sys::Win32::Foundation::FILETIME; 4] = std::mem::zeroed();
            let [a, b, c, d] = &mut t;
            GetProcessTimes(GetCurrentProcess(), a, b, c, d);
            t[2..].iter().map(|f| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 1e7).sum()
        }
    }

    /// 29/12/2026: o travamento depois de 2 horas (85 mil recursos abertos, 760 MB, 31% do processador). Cada leitura
    /// deixava um gerenciador vivo, e todos reagiam a cada mudança da música: 1000 leituras já ocupavam 4 núcleos.
    /// cargo test leituras_antigas -- --ignored
    #[test]
    #[ignore]
    fn leituras_antigas_nao_reagem_a_musica() {
        let (mut m, _) = fake_player();
        (0..1000).for_each(|_| drop(session()));
        let (cpu, t) = (cpu_secs(), std::time::Instant::now());
        for i in 0..20 {
            m.set_metadata(souvlaki::MediaMetadata { title: Some(&format!("teste {i}")), ..Default::default() }).unwrap();
            m.set_playback(souvlaki::MediaPlayback::Playing { progress: Some(souvlaki::MediaPosition(Duration::from_secs(i))) }).unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        let used = (cpu_secs() - cpu) / t.elapsed().as_secs_f64();
        assert!(used < 0.5, "{:.0}% de um núcleo", used * 100.0);
    }

    /// O Spotify aberto depois do Sintron tem de aparecer, e sumir ao fechar. Aqui quem "toca" é o próprio teste, sem som.
    /// cargo test programa_aberto_depois -- --ignored
    #[test]
    #[ignore]
    fn programa_aberto_depois_aparece() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let count = || sessions().unwrap().GetSessions().unwrap().Size().unwrap();
        let before = count();
        let until = |n: u32| (0..50).any(|_| count() == n || {
            unsafe {
                let mut m = std::mem::zeroed();
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
            false
        });
        let (mut m, hwnd) = fake_player();
        m.set_metadata(souvlaki::MediaMetadata { title: Some("teste"), ..Default::default() }).unwrap();
        m.set_playback(souvlaki::MediaPlayback::Playing { progress: None }).unwrap();
        assert!(until(before + 1), "o programa novo não apareceu");
        m.detach().unwrap();
        drop(m);
        unsafe { DestroyWindow(hwnd) };
        assert!(until(before), "o programa fechado não sumiu");
    }
}
