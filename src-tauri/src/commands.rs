//! Comandos Tauri expostos à UI. A reprodução é controlada pela Web API, sempre apontando para o
//! dispositivo do player (device_id informado pela página do SDK).

use crate::appmode::{self, Order};
use crate::{config, player, spotify, AppState};
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

/// Roda trabalho bloqueante (HTTP) fora da thread do async runtime.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct Status {
    client_id: Option<String>,
    logged_in: bool,
    device_ready: bool,
    /// Falta permissão nova: pedir para entrar de novo.
    needs_relogin: bool,
    redirect_uri: &'static str,
    app_mode: bool,
}

#[tauri::command]
pub fn app_status(state: State<'_, AppState>) -> Status {
    appmode::tell_again();
    Status {
        client_id: state.client_id(),
        logged_in: state.spotify.logged_in(),
        device_ready: state.device_id.lock().unwrap().is_some(),
        needs_relogin: state.spotify.missing_scopes(),
        redirect_uri: spotify::REDIRECT_URI,
        app_mode: state.config.lock().unwrap().app_mode,
    }
}

#[tauri::command]
pub fn set_client_id(state: State<'_, AppState>, client_id: String) -> Result<(), String> {
    let id = spotify::client_id_in(&client_id).ok_or("Client ID inválido (são 32 letras e números, de 0 a 9 e de a a f)")?;
    let mut cfg = state.config.lock().unwrap();
    cfg.client_id = Some(id);
    config::save_config(&cfg)
}

/// O Client ID que o usuário acabou de copiar no painel do Spotify. Qualquer outro texto copiado não sai daqui.
#[tauri::command]
pub async fn copied_client_id() -> Result<Option<String>, String> {
    blocking(|| Ok(crate::desktop::clipboard_text().and_then(|t| spotify::client_id_in(&t)))).await
}

#[tauri::command]
pub fn open_spotify_dashboard() -> Result<(), String> {
    tauri_plugin_opener::open_url("https://developer.spotify.com/dashboard/create", None::<&str>).map_err(|e| format!("não abri o navegador: {e}"))
}

/// Liga ou desliga o modo sem Premium. Só na tela de entrada, com a conta desconectada: o player nunca está aberto.
#[tauri::command]
pub async fn set_app_mode(app: AppHandle, on: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    // Um login ainda esperando no navegador abriria o outro player por cima deste modo.
    state.spotify.cancel_login();
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.app_mode = on;
        config::save_config(&cfg)?;
    }
    if !on {
        crate::desktop::on_state(&app, &Value::Null);
    }
    appmode::tell_again();
    Ok(())
}

#[tauri::command]
pub async fn login(app: AppHandle) -> Result<(), String> {
    let cid = app.state::<AppState>().client_id().ok_or("configure o Client ID primeiro")?;
    let app2 = app.clone();
    blocking(move || {
        let state = app2.state::<AppState>();
        state.spotify.login(&cid, |url| {
            tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| format!("não abri o navegador: {e}"))
        })
    })
    .await?;
    player::ensure_edge(&app)
}

#[tauri::command]
pub async fn logout(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        app.state::<AppState>().spotify.logout();
        end_session(&app);
        Ok(())
    })
    .await
}

fn end_session(app: &AppHandle) {
    player::stop_edge(app);
    *app.state::<AppState>().device_id.lock().unwrap() = None;
    crate::desktop::on_state(app, &Value::Null);
}

/// O login venceu: fecha o player, que ficaria preso sem token, e a tela volta para a entrada.
pub fn session_expired(app: &AppHandle) {
    use tauri::Emitter;
    end_session(app);
    let _ = app.emit("logged-out", ());
}

/// O comando vai para o aplicativo do Spotify no modo sem Premium; senão, para o player pela Web API.
async fn control(app: AppHandle, order: Order) -> Result<(), String> {
    if appmode::on(&app) {
        return blocking(move || appmode::send(order)).await;
    }
    let (method, path, query) = match order {
        Order::Play => (Method::PUT, "/me/player/play", vec![]),
        Order::Pause => (Method::PUT, "/me/player/pause", vec![]),
        Order::Next => (Method::POST, "/me/player/next", vec![]),
        Order::Previous => (Method::POST, "/me/player/previous", vec![]),
        Order::Seek(ms) => (Method::PUT, "/me/player/seek", vec![("position_ms", ms.to_string())]),
    };
    player_call(app, method, path, query, None).await
}

/// Chama a Web API no dispositivo do player e transforma erros HTTP em mensagens.
async fn player_call(app: AppHandle, method: Method, path: &'static str, mut query: Vec<(&'static str, String)>, body: Option<Value>) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let cid = state.client_id().ok_or("sem Client ID")?;
        let device = state.device_id.lock().unwrap().clone().ok_or("o player ainda está conectando; tente em alguns segundos")?;
        query.push(("device_id", device));
        let (status, resp) = state.spotify.api(&cid, method, path, &query, body)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(player::http_error(status, &resp))
        }
    })
    .await
}

#[tauri::command]
pub async fn play_uri(app: AppHandle, input: String) -> Result<String, String> {
    let uri = spotify::parse_uri(&input).ok_or("não reconheci o link/URI do Spotify")?;
    if appmode::on(&app) {
        return tauri_plugin_opener::open_url(&uri, None::<&str>).map(|_| uri).map_err(|e| format!("não abri o aplicativo do Spotify: {e}"));
    }
    let body = if uri.starts_with("spotify:track:") || uri.starts_with("spotify:episode:") {
        json!({ "uris": [uri] })
    } else {
        json!({ "context_uri": uri })
    };
    player_call(app, Method::PUT, "/me/player/play", vec![], Some(body)).await?;
    Ok(uri)
}

/// Abre no navegador a tela de letra do player web do Spotify, que mostra a da música que está tocando.
/// Só um link: as regras do Spotify (III.5) não deixam integrar letras de outro serviço no app.
#[tauri::command]
pub fn open_lyrics() -> Result<(), String> {
    tauri_plugin_opener::open_url("https://open.spotify.com/lyrics", None::<&str>).map_err(|e| format!("não abri o navegador: {e}"))
}

/// Traz o aplicativo do Spotify para a frente, sem mudar o que toca: só ele tem o botão de pedir outra seleção ao DJ
/// (a Web API e o SDK não têm, conferido em 26/12/2026).
#[tauri::command]
pub fn open_spotify_app() -> Result<(), String> {
    tauri_plugin_opener::open_url("spotify:", None::<&str>).map_err(|e| format!("não abri o aplicativo do Spotify: {e}"))
}

#[tauri::command]
pub async fn transfer_here(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let cid = state.client_id().ok_or("sem Client ID")?;
        let device = state.device_id.lock().unwrap().clone().ok_or("o player ainda está conectando")?;
        let (status, resp) = state.spotify.api(&cid, Method::PUT, "/me/player", &[], Some(json!({ "device_ids": [device], "play": true })))?;
        if (200..300).contains(&status) { Ok(()) } else { Err(player::http_error(status, &resp)) }
    })
    .await
}

#[tauri::command]
pub async fn pause(app: AppHandle) -> Result<(), String> {
    control(app, Order::Pause).await
}

#[tauri::command]
pub async fn resume(app: AppHandle) -> Result<(), String> {
    control(app, Order::Play).await
}

#[tauri::command]
pub async fn next(app: AppHandle) -> Result<(), String> {
    control(app, Order::Next).await
}

#[tauri::command]
pub async fn prev(app: AppHandle) -> Result<(), String> {
    control(app, Order::Previous).await
}

#[tauri::command]
pub async fn seek(app: AppHandle, position_ms: u64) -> Result<(), String> {
    control(app, Order::Seek(position_ms)).await
}

#[tauri::command]
pub async fn set_volume(app: AppHandle, percent: u8) -> Result<(), String> {
    player_call(app, Method::PUT, "/me/player/volume", vec![("volume_percent", percent.min(100).to_string())], None).await
}
