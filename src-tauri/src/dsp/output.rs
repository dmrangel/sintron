//! Saídas de áudio do Windows. O CamillaDSP só resolve a saída ao abrir (`device: null` vira a padrão daquele
//! momento), então quem acompanha fone que sai e volta é o Sintron: escolhe a saída e manda o nome dela.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Output {
    pub name: String,
    pub default: bool,
}

/// Tocar no próprio cabo faria o som dar voltas (microfonia).
fn is_cable(name: &str) -> bool {
    name.contains("VB-Audio")
}

/// Onde tocar: na saída escolhida, se estiver conectada; senão, na padrão do Windows. A escolha continua
/// guardada e volta a valer quando o aparelho voltar.
pub fn pick<'a>(chosen: Option<&str>, outputs: &'a [Output]) -> Option<&'a str> {
    let usable = || outputs.iter().filter(|o| !is_cable(&o.name));
    usable()
        .find(|o| Some(o.name.as_str()) == chosen)
        .or_else(|| usable().find(|o| o.default))
        .or_else(|| usable().next())
        .map(|o| o.name.as_str())
}

/// Saídas para o menu (sem os cabos).
pub fn choices(outputs: Vec<Output>) -> Vec<Output> {
    outputs.into_iter().filter(|o| !is_cable(&o.name)).collect()
}

#[cfg(windows)]
mod win {
    use super::Output;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
        unsafe {
            // Já iniciado nesta thread não é erro.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        }
    }

    fn name(d: &IMMDevice) -> windows::core::Result<String> {
        unsafe { Ok(d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string()) }
    }

    pub fn id(d: &IMMDevice) -> windows::core::Result<String> {
        unsafe {
            let p = d.GetId()?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(s)
        }
    }

    /// Aparelho pelo nome (entrada ou saída).
    pub fn find(flow: EDataFlow, wanted: &str) -> windows::core::Result<IMMDevice> {
        let all = unsafe { enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)? };
        (0..unsafe { all.GetCount()? })
            .filter_map(|i| unsafe { all.Item(i) }.ok())
            .find(|d| name(d).is_ok_and(|n| n == wanted))
            .ok_or_else(|| windows::core::Error::new(AUDCLNT_E_DEVICE_INVALIDATED, format!("não encontrei \"{wanted}\"")))
    }

    fn active() -> windows::core::Result<(Vec<IMMDevice>, IMMDeviceEnumerator)> {
        unsafe {
            let e = enumerator()?;
            let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            Ok(((0..all.GetCount()?).filter_map(|i| all.Item(i).ok()).collect(), e))
        }
    }

    pub fn list() -> windows::core::Result<Vec<Output>> {
        let (devices, e) = active()?;
        // Sem nenhuma saída o Windows devolve erro aqui: é só não haver padrão.
        let default = unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole) }.and_then(|d| id(&d)).ok();
        Ok(devices.iter().filter_map(|d| Some(Output { name: name(d).ok()?, default: id(d).ok() == default })).collect())
    }

    /// Taxa do formato padrão da saída: em modo compartilhado o WASAPI só aceita essa.
    pub fn rate(wanted: &str) -> Option<u32> {
        rate_of(eRender, wanted)
    }

    /// Idem, de uma entrada ou saída.
    pub fn rate_of(flow: EDataFlow, wanted: &str) -> Option<u32> {
        let d = find(flow, wanted).ok()?;
        unsafe {
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None).ok()?;
            let format = client.GetMixFormat().ok()?;
            let rate = (*format).nSamplesPerSec;
            CoTaskMemFree(Some(format as *const _));
            Some(rate)
        }
    }
}
#[cfg(windows)]
pub use win::{find, id, list, rate, rate_of};

#[cfg(test)]
mod tests {
    use super::*;

    fn outs(names: &[(&str, bool)]) -> Vec<Output> {
        names.iter().map(|(n, d)| Output { name: (*n).into(), default: *d }).collect()
    }

    /// 23/12/2026: o fone saiu, o som foi para os alto-falantes e não voltou quando o fone voltou.
    #[test]
    fn fone_sai_e_volta() {
        let with = outs(&[("Alto-falantes", false), ("Fones", true)]);
        let without = outs(&[("Alto-falantes", true)]);
        for chosen in [None, Some("Fones")] {
            assert_eq!(pick(chosen, &with), Some("Fones"));
            assert_eq!(pick(chosen, &without), Some("Alto-falantes"));
            assert_eq!(pick(chosen, &with), Some("Fones"));
        }
    }

    #[test]
    fn escolha_vale_mais_que_a_padrao() {
        assert_eq!(pick(Some("Alto-falantes"), &outs(&[("Alto-falantes", false), ("Fones", true)])), Some("Alto-falantes"));
    }

    #[test]
    fn nunca_no_cabo() {
        let cable = "CABLE Input (VB-Audio Virtual Cable)";
        assert_eq!(pick(None, &outs(&[(cable, true), ("Fones", false)])), Some("Fones"));
        assert_eq!(pick(Some(cable), &outs(&[(cable, true)])), None);
        assert_eq!(choices(outs(&[(cable, true), ("Fones", false)])).len(), 1);
    }

    /// Só para conferir na máquina: cargo test saidas -- --ignored --nocapture
    #[test]
    #[ignore]
    fn saidas_desta_maquina() {
        for o in list().unwrap() {
            println!("{o:?} {:?} Hz", rate(&o.name));
        }
    }
}
