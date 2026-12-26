//! Instala o VB-CABLE a partir do pacote oficial da VB-Audio. A licença permite distribuir ou embutir o pacote desde
//! que a pessoa veja que é da VB-Audio e possa doar (vb-audio.com/Services/licensing.htm, conferida em 26/12/2026).
//! Aqui ele é baixado do site deles na hora, e quem instala é o instalador deles, à vista.

use crate::procjob::hide_console;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const SITE: &str = "https://vb-audio.com/Cable/";
const PACKAGE: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";
/// Quem assina o instalador.
const SIGNER: &str = "BUREL VINCENT";
/// O pacote tem 1,3 MB.
const MAX: u64 = 20_000_000;

fn system(exe: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    root.join("System32").join(exe)
}

/// PowerShell com o caminho numa variável de ambiente: nada do caminho vira comando.
fn powershell(script: &str, file: &Path) -> Command {
    let mut c = Command::new(system(r"WindowsPowerShell\v1.0\powershell.exe"));
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("SINTRON_FILE", file);
    // Aberto por um PowerShell 7, o 5 herdaria os módulos dele e não acharia o Get-AuthenticodeSignature.
    c.env_remove("PSModulePath");
    hide_console(&mut c);
    c
}

/// A assinatura digital é válida e é do autor do VB-CABLE?
fn signed_by_author(file: &Path) -> bool {
    let script = "$s = Get-AuthenticodeSignature -LiteralPath $env:SINTRON_FILE; \"$($s.Status)|$($s.SignerCertificate.Subject)\"";
    let out = powershell(script, file).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    trusted(&out)
}

fn trusted(answer: &str) -> bool {
    answer.trim().strip_prefix("Valid|").is_some_and(|who| who.starts_with(&format!("CN={SIGNER}")))
}

/// Baixa o pacote para `dir` e devolve o instalador, já conferido.
fn fetch(dir: &Path) -> Result<PathBuf, String> {
    let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
    let resp = http.get(PACKAGE).send().and_then(|r| r.error_for_status()).map_err(|e| format!("não baixei o VB-CABLE: {e}"))?;
    let mut bytes = vec![];
    resp.take(MAX).read_to_end(&mut bytes).map_err(|e| format!("não baixei o VB-CABLE: {e}"))?;
    let zip = dir.join("vbcable.zip");
    std::fs::write(&zip, bytes).map_err(|e| e.to_string())?;
    // O tar do Windows (10 1803 em diante) abre zip.
    let mut tar = Command::new(system("tar.exe"));
    let ok = hide_console(&mut tar).arg("-xf").arg(&zip).arg("-C").arg(dir).status().is_ok_and(|s| s.success());
    let setup = dir.join(if cfg!(target_pointer_width = "64") { "VBCABLE_Setup_x64.exe" } else { "VBCABLE_Setup.exe" });
    if !ok || !setup.is_file() {
        return Err("o pacote do VB-CABLE veio diferente do esperado".into());
    }
    if !signed_by_author(&setup) {
        return Err("a assinatura do instalador do VB-CABLE não confere; nada foi instalado".into());
    }
    Ok(setup)
}

/// Baixa e abre o instalador; volta quando ele fecha. O Windows pede a permissão de administrador.
pub fn install() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("sintron-vbcable-{}-{}", std::process::id(), crate::config::now_secs()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let done = fetch(&dir).and_then(|setup| {
        let script = "$ErrorActionPreference = 'Stop'; Start-Process -FilePath $env:SINTRON_FILE -WorkingDirectory (Split-Path -LiteralPath $env:SINTRON_FILE) -Verb RunAs -Wait";
        let status = powershell(script, &setup).status().map_err(|e| e.to_string())?;
        if status.success() { Ok(()) } else { Err("o Windows não abriu o instalador (a permissão foi recusada?)".into()) }
    });
    let _ = std::fs::remove_dir_all(&dir);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_abre_instalador_assinado_pelo_autor() {
        assert!(trusted("Valid|CN=BUREL VINCENT Entrepreneur individuel, O=BUREL VINCENT Entrepreneur individuel, C=FR\r\n"));
        for bad in ["", "NotSigned|", "HashMismatch|CN=BUREL VINCENT", "Valid|CN=Outro, O=BUREL VINCENT", "Valid|"] {
            assert!(!trusted(bad), "{bad}");
        }
        // De ponta a ponta com um arquivo sem assinatura: este executável de teste.
        assert!(!signed_by_author(&std::env::current_exe().unwrap()));
    }

    /// Baixa o pacote oficial e confere a assinatura, sem abrir o instalador: cargo test pacote_do_cabo -- --ignored
    #[test]
    #[ignore]
    fn pacote_do_cabo() {
        let dir = std::env::temp_dir().join(format!("sintron_cabo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = fetch(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        r.unwrap();
    }
}
