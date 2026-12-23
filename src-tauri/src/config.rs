//! Arquivos do app em %APPDATA%\Sintron (config e tokens) e %LOCALAPPDATA%\Sintron (perfil do Edge, logs).
//! Nada disso vai para o repositório.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn roaming_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Sintron")
}

pub fn local_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Sintron")
}

/// O app se chamava Spotron até 23/12/2026: leva login, presets, perfil do player e dados da UI para
/// as pastas com o nome novo. Só move se a pasta nova ainda não existir; roda antes de tudo no main.
pub fn migrate_from_spotron() {
    let ui = |name: &str| local_dir().with_file_name(name);
    for (old, new) in [
        (roaming_dir().with_file_name("Spotron"), roaming_dir()),
        (local_dir().with_file_name("Spotron"), local_dir()),
        (ui("dev.spotron.app"), ui("dev.sintron.app")),
    ] {
        move_dir(&old, &new);
    }
}

fn move_dir(old: &std::path::Path, new: &std::path::Path) -> bool {
    old.is_dir() && !new.exists() && std::fs::rename(old, new).is_ok()
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Client ID do app de desenvolvedor do Spotify (público no fluxo PKCE).
    pub client_id: Option<String>,
    /// Fechar a janela encerra o app, em vez de deixá-lo na bandeja.
    #[serde(default)]
    pub quit_on_close: bool,
    #[serde(default)]
    pub shortcuts: Shortcuts,
    /// Sem Premium: o aplicativo do Spotify toca e o Sintron só equaliza (appmode.rs).
    #[serde(default)]
    pub app_mode: bool,
}

/// Atalhos globais por ação (ver desktop::action_of), no formato "Ctrl+Alt+KeyS". Vazio = sem atalho.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shortcuts {
    pub enabled: bool,
    pub keys: BTreeMap<String, String>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        let keys = [
            ("toggle", "Ctrl+Alt+Space"),
            ("next", "Ctrl+Alt+ArrowRight"),
            ("previous", "Ctrl+Alt+ArrowLeft"),
            ("volume_up", "Ctrl+Alt+ArrowUp"),
            ("volume_down", "Ctrl+Alt+ArrowDown"),
            ("show", "Ctrl+Alt+KeyS"),
        ];
        Self { enabled: false, keys: keys.map(|(a, k)| (a.into(), k.into())).into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub scope: Option<String>,
    /// Quando o usuário autorizou. O refresh token vale 6 meses a partir daqui (regra do Spotify de
    /// jun/2026) e renovar o access token não estende esse prazo.
    #[serde(default)]
    pub authorized_at: Option<u64>,
}

fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    let raw = std::fs::read_to_string(roaming_dir().join(name)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save<T: Serialize>(name: &str, value: &T) -> Result<(), String> {
    let dir = roaming_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let raw = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(name), raw).map_err(|e| e.to_string())
}

pub fn load_config() -> Config {
    load("config.json").unwrap_or_default()
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    save("config.json", cfg)
}

pub fn load_tokens() -> Option<Tokens> {
    load("tokens.json")
}

pub fn save_tokens(t: &Tokens) -> Result<(), String> {
    save("tokens.json", t)
}

pub fn delete_tokens() {
    let _ = std::fs::remove_file(roaming_dir().join("tokens.json"));
}

#[cfg(test)]
mod tests {
    use super::{move_dir, Config, Shortcuts};

    #[test]
    fn config_antiga_continua_valendo() {
        let c: Config = serde_json::from_str(r#"{ "client_id": "abc" }"#).unwrap();
        assert_eq!((c.client_id.as_deref(), c.quit_on_close, c.shortcuts), (Some("abc"), false, Shortcuts::default()));
    }

    #[test]
    fn migracao_nao_sobrescreve() {
        let base = std::env::temp_dir().join(format!("sintron_mig_{}", std::process::id()));
        let (old, new) = (base.join("velho"), base.join("novo"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("tokens.json"), "a").unwrap();
        assert!(move_dir(&old, &new));
        assert_eq!(std::fs::read_to_string(new.join("tokens.json")).unwrap(), "a");
        // Pasta nova já existe: não mexe em nenhuma das duas.
        std::fs::create_dir_all(&old).unwrap();
        assert!(!move_dir(&old, &new));
        assert!(old.exists() && new.join("tokens.json").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
