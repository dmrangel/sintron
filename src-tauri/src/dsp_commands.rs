//! Comandos Tauri do DSP: preset atual, liga/desliga, biblioteca de presets, importação AutoEQ e estado.

use crate::dsp::preset::{self, Preset};
use crate::dsp::{self, DspSettings, DspStatus};
use crate::AppState;
use tauri::{AppHandle, Manager, State};

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn dsp_get(state: State<'_, AppState>) -> DspSettings {
    state.dsp.settings.lock().unwrap().clone()
}

/// Troca o preset atual e aplica ao vivo.
#[tauri::command]
pub async fn dsp_set_preset(app: AppHandle, preset: Preset) -> Result<(), String> {
    blocking(move || {
        let dsp = &app.state::<AppState>().dsp;
        dsp.settings.lock().unwrap().preset = preset;
        dsp.apply()
    })
    .await
}

#[tauri::command]
pub async fn dsp_set_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    blocking(move || {
        let dsp = &app.state::<AppState>().dsp;
        dsp.settings.lock().unwrap().enabled = enabled;
        dsp.apply()
    })
    .await
}

/// Volume do app no CamillaDSP e, sem o cabo, no player.
pub fn set_volume(app: &AppHandle, percent: f64) -> Result<(), String> {
    let r = app.state::<AppState>().dsp.set_volume(percent);
    crate::player::push_volume(app);
    r
}

/// Volume do app (0–100).
#[tauri::command]
pub async fn dsp_set_volume(app: AppHandle, percent: f64) -> Result<(), String> {
    blocking(move || set_volume(&app, percent)).await
}

#[derive(serde::Serialize)]
pub struct Outputs {
    /// None = acompanhar a padrão do Windows.
    chosen: Option<String>,
    current: Option<String>,
    list: Vec<dsp::output::Output>,
}

#[tauri::command]
pub async fn audio_outputs(app: AppHandle) -> Result<Outputs, String> {
    blocking(move || {
        let dsp = &app.state::<AppState>().dsp;
        let list = dsp::output::list().map_err(|e| format!("não listei as saídas de áudio: {e}"))?;
        let chosen = dsp.settings.lock().unwrap().devices.playback_device.clone();
        Ok(Outputs { chosen, current: dsp.current_output(), list: dsp::output::choices(list) })
    })
    .await
}

#[tauri::command]
pub async fn set_audio_output(app: AppHandle, name: Option<String>) -> Result<(), String> {
    blocking(move || {
        let dsp = &app.state::<AppState>().dsp;
        dsp.settings.lock().unwrap().devices.playback_device = name;
        dsp.refresh_output(false);
        dsp.apply()
    })
    .await
}

#[tauri::command]
pub async fn dsp_status(app: AppHandle) -> Result<DspStatus, String> {
    blocking(move || Ok(app.state::<AppState>().dsp.status())).await
}

#[derive(serde::Serialize)]
pub struct RaceInfo {
    delay_us: f64,
    delay_samples: usize,
    gain_db: f64,
}

/// O que o R.A.C.E. realmente aplica: atraso arredondado para amostras e compensação de ganho.
#[tauri::command]
pub fn race_info(state: State<'_, AppState>, params: crate::dsp::spatial::Ambiophonics) -> RaceInfo {
    let fs = state.dsp.settings.lock().unwrap().devices.capture_samplerate as f64;
    let (_, _, d) = crate::dsp::spatial::race_impulse(&params, fs);
    RaceInfo { delay_us: d as f64 / fs * 1e6, delay_samples: d, gain_db: crate::dsp::spatial::race_gain(&params, fs) }
}

#[tauri::command]
pub fn autoeq_parse(name: String, text: String) -> Result<preset::Correction, String> {
    preset::parse_autoeq(name.trim(), &text)
}

/// O nome sem o que o Windows não aceita em arquivos ("Hip-hop / trap" vira "Hip-hop - trap").
fn clean_name(name: &str) -> Result<String, String> {
    let text = name.replace(['/', '\\', '|'], "-").chars().filter(|c| !r#":*?"<>"#.contains(*c) && !c.is_control()).collect::<String>();
    let text = text.trim().trim_end_matches('.').trim_end().to_owned();
    if text.is_empty() { Err("nome de preset vazio".into()) } else { Ok(text) }
}

fn preset_path(name: &str) -> Result<std::path::PathBuf, String> {
    Ok(dsp::presets_dir().join(format!("{}.json", clean_name(name)?)))
}

#[tauri::command]
pub fn preset_list() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dsp::presets_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

#[tauri::command]
pub fn preset_save(mut preset: Preset, name: String) -> Result<String, String> {
    preset.name = clean_name(&name)?;
    crate::config::write_json(&preset_path(&name)?, || &preset)?;
    Ok(preset.name)
}

/// Tudo neutro.
#[tauri::command]
pub fn preset_flat() -> Preset {
    Preset::default()
}

#[tauri::command]
pub fn preset_load(name: String) -> Result<Preset, String> {
    let raw = std::fs::read_to_string(preset_path(&name)?).map_err(|e| e.to_string())?;
    let mut p: Preset = serde_json::from_str(&raw).map_err(|e| format!("preset inválido: {e}"))?;
    // Vale o nome do arquivo, que é o da lista (até 27/12/2026 os dois podiam ser diferentes).
    p.name = clean_name(&name)?;
    Ok(p)
}

#[tauri::command]
pub fn preset_delete(name: String) -> Result<(), String> {
    std::fs::remove_file(preset_path(&name)?).map_err(|e| e.to_string())
}

/// Abre Configurações > Som > Mixer de volume (para mandar o Edge do player para o "CABLE Input").
#[tauri::command]
pub fn open_volume_mixer() -> Result<(), String> {
    tauri_plugin_opener::open_url("ms-settings:apps-volume", None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cable_installed() -> Result<bool, String> {
    blocking(|| Ok(crate::route::has_cable())).await
}

/// Baixa e abre o instalador do VB-CABLE (cable.rs). Volta quando ele fecha; devolve se o cabo já apareceu.
#[tauri::command]
pub async fn install_cable() -> Result<bool, String> {
    blocking(|| {
        crate::cable::install()?;
        // O Windows leva alguns segundos para mostrar o aparelho novo.
        for _ in 0..10 {
            if crate::route::has_cable() {
                return Ok(true);
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        Ok(false)
    })
    .await
}

#[tauri::command]
pub fn open_cable_site() -> Result<(), String> {
    tauri_plugin_opener::open_url(crate::cable::SITE, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 27/12/2026: "Hip-hop / trap" era salvo sem a barra, e a tela o dava como não salvo e não deixava apagar.
    #[test]
    fn nome_do_preset_e_o_do_arquivo() {
        let name = |n: &str| clean_name(n).unwrap();
        assert_eq!(name("Hip-hop / trap"), "Hip-hop - trap");
        assert_eq!(name("  Meu fone. "), "Meu fone");
        assert_eq!(name("a:b?c"), "abc");
        assert_eq!(name(&name("Sony WH-1000XM4/XM5")), "Sony WH-1000XM4-XM5");
        assert!(clean_name(" ?: ").is_err());
        assert!(!preset_path("..\\..\\fora").unwrap().to_string_lossy().contains("..\\"));
        assert_eq!(preset_flat(), Preset::default());
    }

    /// A tela usa este preset nos testes: se um campo mudar de nome aqui, ela quebra lá.
    /// Para atualizar: SINTRON_ATUALIZA=1 cargo test preset_igual_ao_da_tela
    #[test]
    fn preset_igual_ao_da_tela() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/preset.json");
        let now = serde_json::to_string_pretty(&Preset::default()).unwrap() + "\n";
        if std::env::var_os("SINTRON_ATUALIZA").is_some() {
            std::fs::write(&file, &now).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap().replace('\r', ""), now);
    }
}
