//! OAuth (Authorization Code + PKCE) e cliente da Web API, com renovação automática do token.
//! Validado no Spike C (spikes/fase0/api/api.py). Endpoints conferidos contra o changelog de
//! fev/2026 da Web API (modo de desenvolvimento): todos os de /me/player continuam disponíveis.
//! Tudo aqui é bloqueante: chamar de threads próprias ou via spawn_blocking.

use crate::config::{self, Tokens};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use reqwest::blocking::Client;
use reqwest::Method;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const REDIRECT_PORT: u16 = 8888;
pub const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
const AUTH_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const API: &str = "https://api.spotify.com/v1";
const SCOPES: &str = "streaming user-read-email user-read-private user-read-playback-state \
    user-modify-playback-state user-read-currently-playing playlist-read-private \
    playlist-read-collaborative user-library-read user-library-modify user-read-recently-played \
    user-top-read";

pub struct Spotify {
    http: Client,
    tokens: Mutex<Option<Tokens>>,
    /// Uma renovação por vez: duas simultâneas com o mesmo refresh token podem invalidar uma à outra.
    refreshing: Mutex<()>,
    /// Conta as tentativas de login: uma nova encerra a que está esperando o navegador.
    attempt: AtomicU32,
    expired: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// Endpoints em espera depois de um 429: insistir antes da hora só piora (regra do Spotify).
    paused: Mutex<HashMap<String, Pause>>,
}

#[derive(Clone, Copy)]
struct Pause {
    until: Instant,
    quota: bool,
}


/// Mensagem quando o refresh token venceu ou foi revogado (a UI volta para a tela de login).
pub const SESSION_EXPIRED: &str = "sua sessão no Spotify expirou; entre de novo";

/// O usuário começou outro login (trocou o Client ID, por exemplo).
pub const LOGIN_REPLACED: &str = "login cancelado";

/// O login anterior leva um instante para soltar a porta.
fn listen(port: u16) -> Result<tiny_http::Server, String> {
    let start = Instant::now();
    loop {
        match tiny_http::Server::http(("127.0.0.1", port)) {
            Ok(s) => return Ok(s),
            Err(_) if start.elapsed() < Duration::from_secs(3) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("porta {port} ocupada por outro programa ({e})")),
        }
    }
}

/// Um Client ID (ou, sem dar para distinguir, um Client secret): 32 caracteres hexadecimais.
pub fn client_id_in(text: &str) -> Option<String> {
    let id = text.trim();
    (id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| id.to_owned())
}

fn random_b64(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

impl Spotify {
    pub fn new() -> Self {
        Self {
            http: Client::builder().timeout(Duration::from_secs(20)).build().expect("cliente HTTP"),
            tokens: Mutex::new(config::load_tokens()),
            refreshing: Mutex::new(()),
            attempt: AtomicU32::new(0),
            expired: Default::default(),
            paused: Mutex::new(HashMap::new()),
        }
    }

    pub fn logged_in(&self) -> bool {
        self.tokens.lock().unwrap().is_some()
    }

    /// O login atual não tem todas as permissões que esta versão pede?
    pub fn missing_scopes(&self) -> bool {
        self.tokens.lock().unwrap().as_ref().is_some_and(|t| {
            let have: Vec<&str> = t.scope.as_deref().unwrap_or("").split_whitespace().collect();
            SCOPES.split_whitespace().any(|s| !have.contains(&s))
        })
    }

    /// Chamado quando o Spotify recusa o login guardado.
    pub fn on_expired(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.expired.set(Box::new(f));
    }

    pub fn cancel_login(&self) {
        self.attempt.fetch_add(1, Ordering::SeqCst);
    }

    pub fn logout(&self) {
        *self.tokens.lock().unwrap() = None;
        config::delete_tokens();
    }

    fn post_token(&self, form: &[(&str, &str)]) -> Result<Value, String> {
        let r = self.http.post(TOKEN_URL).form(form).send().map_err(|e| format!("token: {e}"))?;
        let status = r.status();
        let body: Value = r.json().map_err(|e| format!("token: {e}"))?;
        if body["error"] == "invalid_grant" {
            return Err(SESSION_EXPIRED.into());
        }
        if !status.is_success() {
            return Err(format!("token: HTTP {status} {}", body["error_description"].as_str().unwrap_or("")));
        }
        Ok(body)
    }

    fn store(&self, resp: &Value, old: Option<&Tokens>) -> Result<String, String> {
        let t = Tokens {
            access_token: resp["access_token"].as_str().ok_or("token sem access_token")?.to_owned(),
            // O Spotify pode não devolver um refresh token novo na renovação: manter o antigo.
            refresh_token: resp["refresh_token"].as_str().map(str::to_owned).or(old.map(|o| o.refresh_token.clone())).ok_or("token sem refresh_token")?,
            expires_at: config::now_secs() + resp["expires_in"].as_u64().unwrap_or(3600),
            scope: resp["scope"].as_str().map(str::to_owned).or(old.and_then(|o| o.scope.clone())),
            authorized_at: match old {
                Some(o) => o.authorized_at,
                None => Some(config::now_secs()),
            },
        };
        let mut now = self.tokens.lock().unwrap();
        // Saiu da conta durante a renovação: não volta sozinho.
        if old.is_some_and(|o| now.as_ref().is_none_or(|n| n.refresh_token != o.refresh_token)) {
            return Err("não logado".into());
        }
        let token = t.access_token.clone();
        // Sem conseguir gravar, o login novo ainda vale até fechar o app.
        if let Err(e) = config::save_tokens(&t) {
            crate::logbook::write("login", &format!("não guardei o login: {e}"));
        }
        *now = Some(t);
        Ok(token)
    }

    /// Login PKCE: abre o navegador padrão e espera o redirect em 127.0.0.1:8888 (até 5 min).
    pub fn login(&self, client_id: &str, open_url: impl Fn(&str) -> Result<(), String>) -> Result<(), String> {
        let verifier = random_b64(64);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = random_b64(16);
        let url = url::Url::parse_with_params(
            AUTH_URL,
            &[
                ("client_id", client_id),
                ("response_type", "code"),
                ("redirect_uri", REDIRECT_URI),
                ("code_challenge_method", "S256"),
                ("code_challenge", &challenge),
                ("state", &state),
                ("scope", SCOPES),
            ],
        )
        .map_err(|e| e.to_string())?;

        let mine = self.attempt.fetch_add(1, Ordering::SeqCst) + 1;
        let server = listen(REDIRECT_PORT)?;
        open_url(url.as_str())?;

        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        let code = loop {
            if self.attempt.load(Ordering::SeqCst) != mine {
                return Err(LOGIN_REPLACED.into());
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err("login expirou (5 min sem resposta do navegador)".into());
            }
            let Some(req) = server.recv_timeout(left.min(Duration::from_millis(200))).map_err(|e| e.to_string())? else { continue };
            let full = url::Url::parse(&format!("http://127.0.0.1{}", req.url())).map_err(|e| e.to_string())?;
            if full.path() != "/callback" {
                let _ = req.respond(tiny_http::Response::empty(404));
                continue;
            }
            let q: std::collections::HashMap<_, _> = full.query_pairs().into_owned().collect();
            let ok = q.get("state") == Some(&state) && q.contains_key("code");
            let msg = if ok { "Login concluído. Pode fechar esta aba e voltar ao Sintron." } else { "Login falhou. Volte ao Sintron e tente de novo." };
            let html = format!("<!doctype html><meta charset=utf-8><p style=\"font:16px system-ui\">{msg}</p>");
            let header = tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
            let _ = req.respond(tiny_http::Response::from_string(html).with_header(header));
            if ok {
                break q["code"].clone();
            }
            return Err(format!("login recusado: {}", q.get("error").map(String::as_str).unwrap_or("state inválido")));
        };

        let resp = self.post_token(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", &verifier),
        ])?;
        self.store(&resp, None).map(|_| ())
    }

    /// Access token válido por pelo menos `min_left` segundos (renova se preciso).
    pub fn access_token(&self, client_id: &str, min_left: u64) -> Result<String, String> {
        let valid = |t: &Tokens| t.expires_at > config::now_secs() + min_left;
        let current = self.tokens.lock().unwrap().clone().ok_or("não logado")?;
        if valid(&current) {
            return Ok(current.access_token);
        }
        let _one = self.refreshing.lock().unwrap();
        // Outra thread pode ter renovado enquanto esperávamos.
        let current = self.tokens.lock().unwrap().clone().ok_or("não logado")?;
        if valid(&current) {
            return Ok(current.access_token);
        }
        let resp = match self.post_token(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &current.refresh_token),
            ("client_id", client_id),
        ]) {
            Ok(r) => r,
            Err(e) => {
                if e == SESSION_EXPIRED {
                    self.logout();
                    if let Some(f) = self.expired.get() {
                        f();
                    }
                }
                return Err(e);
            }
        };
        self.store(&resp, Some(&current))
    }

    /// Chamada à Web API. Devolve (status, corpo JSON ou Null).
    pub fn api(
        &self,
        client_id: &str,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<(u16, Value), String> {
        let endpoint = endpoint(&method, path);
        let pause = self.paused.lock().unwrap().get(&endpoint).copied();
        if let Some(e) = pause.and_then(|p| pause_text(p, Instant::now())) {
            return Err(e);
        }
        let token = self.access_token(client_id, 120)?;
        let is_get = method == Method::GET;
        let mut req = self.http.request(method, format!("{API}{path}")).bearer_auth(token).query(query);
        req = match body {
            Some(b) => req.json(&b),
            None if is_get => req,
            // Endpoints PUT/POST/DELETE sem corpo exigem Content-Length: 0.
            None => req.header("Content-Length", "0"),
        };
        let r = req.send().map_err(|e| format!("{path}: {e}"))?;
        let status = r.status().as_u16();
        let retry = r.headers().get("retry-after").and_then(|h| h.to_str().ok()).map(str::to_owned);
        let text = r.text().unwrap_or_default();
        let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        log_request(&endpoint, units(query), status, retry.as_deref());
        if status == 429 {
            let quota = json["error"]["reason"] == "QUOTA_EXCEEDED";
            let secs = retry.and_then(|s| s.trim().parse().ok()).unwrap_or(if quota { 600 } else { 5 });
            let now = Instant::now();
            // Teto de um dia: um valor absurdo não pode travar a tela (nem estourar o Instant).
            let pause = Pause { until: now + Duration::from_secs(secs.clamp(1, 86_400)), quota };
            self.paused.lock().unwrap().insert(endpoint, pause);
            return Err(pause_text(pause, now).unwrap_or_default());
        }
        Ok((status, json))
    }
}

/// Quantos itens o pedido busca: o Spotify desconta a cota por item.
fn units(query: &[(&str, String)]) -> usize {
    query.iter().find(|(k, _)| *k == "ids").map_or(1, |(_, v)| v.split(',').count())
}

/// Um pedido por linha em api.log (hora, endpoint, itens, resposta), para saber o que gasta a cota.
/// Sem o texto da busca, IDs nem token.
fn log_request(endpoint: &str, units: usize, status: u16, retry: Option<&str>) {
    let dir = config::local_dir();
    let path = dir.join("api.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&path, dir.join("api.old.log"));
    }
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let wait = retry.map(|s| format!(" retry-after={s}")).unwrap_or_default();
        let _ = writeln!(f, "[{}] {endpoint} itens={units} {status}{wait}", config::now_secs());
    }
}

/// O endpoint sem os IDs: "GET /albums/{id}/tracks" é o mesmo para qualquer álbum.
fn endpoint(method: &Method, path: &str) -> String {
    let is_id = |s: &str| s.len() == 22 && s.chars().all(|c| c.is_ascii_alphanumeric());
    let shape: Vec<_> = path.split('/').map(|s| if is_id(s) { "{id}" } else { s }).collect();
    format!("{method} {}", shape.join("/"))
}

/// Aviso com o tempo que falta, ou None se a espera acabou.
fn pause_text(p: Pause, now: Instant) -> Option<String> {
    let left = p.until.checked_duration_since(now).filter(|d| !d.is_zero())?.as_secs_f64().ceil() as u64;
    let time = match left {
        0..=90 => format!("{left} s"),
        91..=5400 => format!("{} min", left.div_ceil(60)),
        _ => format!("{} h", left.div_ceil(3600)),
    };
    Some(if p.quota {
        format!("a cota do Spotify para esta parte do app acabou; ela volta em até {time}")
    } else {
        format!("o Spotify pediu uma pausa; tente de novo em {time}")
    })
}

/// Converte links do open.spotify.com e URIs em URI do Spotify.
/// Ex.: https://open.spotify.com/intl-pt/track/ID?si=... -> spotify:track:ID
pub fn parse_uri(input: &str) -> Option<String> {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix("spotify:") {
        let mut parts = rest.split(':');
        let (kind, id) = (parts.next()?, parts.next()?);
        return valid(kind, id);
    }
    let url = url::Url::parse(s).ok()?;
    if url.host_str()? != "open.spotify.com" {
        return None;
    }
    let segs: Vec<_> = url.path_segments()?.filter(|p| !p.is_empty() && !p.starts_with("intl-")).collect();
    match segs.as_slice() {
        [kind, id, ..] => valid(kind, id),
        _ => None,
    }
}

fn valid(kind: &str, id: &str) -> Option<String> {
    let kinds = ["track", "album", "playlist", "artist", "episode", "show"];
    (kinds.contains(&kind) && !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| format!("spotify:{kind}:{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::Method;
    use std::time::{Duration, Instant};

    /// 23/12/2026: com a cota esgotada o app seguia chamando e não dizia quando ela voltava.
    #[test]
    fn espera_do_429() {
        let now = Instant::now();
        let p = |secs, quota| Pause { until: now + Duration::from_secs(secs), quota };
        assert!(pause_text(p(7200, true), now).unwrap().ends_with("volta em até 2 h"));
        assert!(pause_text(p(600, true), now).unwrap().ends_with("volta em até 10 min"));
        assert!(pause_text(p(5, false), now).unwrap().ends_with("em 5 s"));
        assert_eq!(pause_text(p(5, true), now + Duration::from_secs(5)), None);
    }

    #[test]
    fn cota_conta_por_item() {
        assert_eq!(units(&[("ids", "a,b,c".into())]), 3);
        assert_eq!(units(&[("limit", "50".into())]), 1);
    }

    #[test]
    fn espera_vale_para_o_endpoint_todo() {
        let get = |p| endpoint(&Method::GET, p);
        assert_eq!(get("/albums/1HPQtDNiXB8gSFWX0nG3wA/tracks"), get("/albums/37i9dQZF1DXcBWIGoYBM5M/tracks"));
        assert_ne!(get("/me/tracks"), get("/me/player/recently-played"));
        assert_ne!(get("/me/player"), endpoint(&Method::PUT, "/me/player"));
    }

    #[test]
    fn links_e_uris() {
        assert_eq!(parse_uri("spotify:track:1HPQtDNiXB8gSFWX0nG3wA").as_deref(), Some("spotify:track:1HPQtDNiXB8gSFWX0nG3wA"));
        assert_eq!(
            parse_uri("https://open.spotify.com/intl-pt/track/1HPQtDNiXB8gSFWX0nG3wA?si=abc").as_deref(),
            Some("spotify:track:1HPQtDNiXB8gSFWX0nG3wA")
        );
        assert_eq!(parse_uri("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M").as_deref(), Some("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"));
        assert_eq!(parse_uri("https://example.com/track/abc"), None);
        assert_eq!(parse_uri("spotify:user:abc"), None);
        assert_eq!(parse_uri("bobagem"), None);
    }

    /// Com o Client ID errado o navegador mostra um erro e nunca volta: trocar e tentar de novo dava "porta ocupada" por 5 min.
    #[test]
    fn login_novo_encerra_o_que_esta_esperando() {
        let s = Spotify::new();
        std::thread::scope(|t| {
            let first = t.spawn(|| s.login("errado", |_| Ok(())));
            std::thread::sleep(Duration::from_millis(300));
            // O segundo consegue a porta e é recusado aqui mesmo, sem ir à internet.
            assert_eq!(s.login("certo", |_| Err("abriu".into())), Err("abriu".into()));
            assert_eq!(first.join().unwrap(), Err(LOGIN_REPLACED.into()));
        });
    }

    /// 27/12/2026: sair da conta enquanto o login era renovado trazia a conta de volta.
    #[test]
    fn renovacao_atrasada_nao_desfaz_o_sair() {
        let s = Spotify::new();
        let reply = |n: u32| serde_json::json!({ "access_token": format!("a{n}"), "refresh_token": format!("r{n}"), "expires_in": 3600 });
        assert_eq!(s.store(&reply(1), None).as_deref(), Ok("a1"));
        let old = s.tokens.lock().unwrap().clone().unwrap();
        assert_eq!(s.store(&reply(2), Some(&old)).as_deref(), Ok("a2"), "a renovação normal vale");
        let old = s.tokens.lock().unwrap().clone().unwrap();
        s.logout();
        assert!(s.store(&reply(3), Some(&old)).is_err());
        assert!(!s.logged_in());
        assert!(config::load_tokens().is_none(), "voltaria ao abrir o app");
    }

    #[test]
    fn reconhece_o_client_id_copiado() {
        let id = "0123456789abcdef0123456789ABCDEF";
        assert_eq!(client_id_in(&format!(" {id}\r\n")).as_deref(), Some(id));
        for other in ["", "olá", "http://127.0.0.1:8888/callback", &id[1..], &format!("{id} {id}"), &"é".repeat(16)] {
            assert_eq!(client_id_in(other), None, "{other}");
        }
    }
}
