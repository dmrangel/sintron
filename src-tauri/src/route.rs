//! Leva o som de um programa para o cabo e devolve depois: o Edge do player (player.rs) ou o aplicativo do
//! Spotify (modo sem Premium, appmode.rs). O Windows guarda a escolha por executável (conferido em 26/12/2026):
//! ela vale também para o Edge em que o usuário navega, que ficaria mudo com o Sintron fechado. Por isso o `restore`.
//! É a mesma preferência "saída por aplicativo" do Mixer de volume. O Windows não documenta essa função; a
//! interface foi conferida no EarTrumpet (github.com/File-New-Project/EarTrumpet, IAudioPolicyConfigFactory).

use crate::dsp::output;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{IInspectable, Interface, GUID, HRESULT, HSTRING};
use windows::Win32::Media::Audio::{eConsole, eMultimedia, eRender};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::WinRT::RoGetActivationFactory;

const CABLE: &str = "CABLE Input (VB-Audio Virtual Cable)";
/// Windows 11 (e 10 mais novo) e Windows 10 até 21H2: mesma tabela de funções, identificador diferente.
const VERSIONS: [GUID; 2] = [GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324), GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258)];
/// IInspectable (6) + 19 funções que não usamos.
const SET: usize = 25;
const GET: usize = 26;

/// Quem é levado para o cabo.
pub struct Route {
    name: &'static str,
    /// O que ele usava antes ("" = padrão do Windows). None = não mudamos nada.
    before: Mutex<Option<HSTRING>>,
    /// Marca em disco de que a escolha do Windows ainda aponta para o cabo: com o programa fechado ela não pode ser
    /// desfeita, e na próxima vez ele abriria mudo (27/12/2026).
    owed: &'static str,
}
pub static SPOTIFY: Route = Route { name: "Spotify", before: Mutex::new(None), owed: "rota-spotify.json" };
pub static EDGE: Route = Route { name: "Edge", before: Mutex::new(None), owed: "rota-edge.json" };

/// Uma mudança por vez, e nenhuma ida ao cabo depois de `close`.
static ONE: Mutex<()> = Mutex::new(());
static CLOSING: AtomicBool = AtomicBool::new(false);
/// O app está fechando: a partir daqui só se devolve.
pub fn close() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    CLOSING.store(true, Ordering::SeqCst);
}
pub fn closing() -> bool {
    CLOSING.load(Ordering::SeqCst)
}

struct Policy(IInspectable);

impl Policy {
    fn open() -> windows::core::Result<Self> {
        let f: IInspectable = unsafe { RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig"))? };
        let mut last = HRESULT(0);
        for id in VERSIONS {
            let mut p = std::ptr::null_mut();
            last = unsafe { f.query(&id, &mut p) };
            if last.is_ok() && !p.is_null() {
                return Ok(Self(unsafe { IInspectable::from_raw(p) }));
            }
        }
        Err(last.into())
    }

    unsafe fn method(&self, index: usize) -> *const c_void {
        *(*(self.0.as_raw() as *const *const *const c_void)).add(index)
    }

    /// Vazio = padrão do Windows.
    fn get(&self, pid: u32) -> windows::core::Result<HSTRING> {
        let mut out = HSTRING::new();
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut HSTRING) -> HRESULT = std::mem::transmute(self.method(GET));
            f(self.0.as_raw(), pid, eRender.0, eMultimedia.0, &mut out).ok()?;
        }
        Ok(out)
    }

    fn set(&self, pid: u32, device: &HSTRING) -> windows::core::Result<()> {
        unsafe {
            // O texto é só emprestado à função: um HSTRING é um ponteiro (nulo se vazio).
            let raw: *mut c_void = std::mem::transmute_copy(device);
            let f: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT = std::mem::transmute(self.method(SET));
            f(self.0.as_raw(), pid, eRender.0, eMultimedia.0, raw).ok()?;
            f(self.0.as_raw(), pid, eRender.0, eConsole.0, raw).ok()
        }
    }
}

pub fn has_cable() -> bool {
    output::find(eRender, CABLE).is_ok()
}

fn cable() -> Result<HSTRING, String> {
    let id = output::find(eRender, CABLE).and_then(|d| output::id(&d)).map_err(|_| "O VB-CABLE não está instalado.")?;
    Ok(HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")))
}

pub fn spotify_pids() -> Vec<u32> {
    pids_of("spotify.exe")
}

pub fn pids_of(exe: &str) -> Vec<u32> {
    let mut pids = vec![];
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return pids };
        let mut p = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        while more {
            let len = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            if String::from_utf16_lossy(&p.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                pids.push(p.th32ProcessID);
            }
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(all);
    }
    pids
}

fn move_to(policy: &Policy, pids: &[u32], device: &HSTRING) -> Result<Option<HSTRING>, String> {
    let mut before = None;
    for pid in pids {
        // O Windows só conhece o processo que já abriu o áudio; os outros do Spotify dão erro, e tudo bem.
        let Ok(old) = policy.get(*pid) else { continue };
        if old != *device {
            policy.set(*pid, device).map_err(|e| e.message())?;
            before.get_or_insert(old);
        }
    }
    Ok(before)
}

impl Route {
    fn note(&self) -> std::path::PathBuf {
        crate::config::local_dir().join(self.owed)
    }

    /// Falta devolver a saída dele?
    pub fn pending(&self) -> bool {
        self.note().exists()
    }

    /// Garante o programa no cabo. Barato: pode ser chamado de tempos em tempos.
    /// Ok(false) = ele ainda não abriu o áudio, e o Windows não o conhece.
    pub fn to_cable(&self, pids: &[u32]) -> Result<bool, String> {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        if closing() {
            return Ok(false);
        }
        let cable = cable()?;
        let fail = |e: String| format!("O Windows não deixou mudar a saída do {}: {e}", self.name);
        let policy = Policy::open().map_err(|e| fail(e.message()))?;
        if let Some(old) = move_to(&policy, pids, &cable).map_err(fail)? {
            self.before.lock().unwrap().get_or_insert(old);
        }
        let there = pids.iter().any(|p| policy.get(*p).is_ok_and(|now| now == cable));
        if there && !self.pending() {
            let before = self.before.lock().unwrap().clone().unwrap_or_default().to_string();
            let _ = crate::config::write_json(&self.note(), || before);
        }
        Ok(there)
    }

    /// Devolve a saída de antes: sem o Sintron, o cabo é mudo.
    pub fn restore(&self, pids: &[u32]) {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let saved = || crate::config::read_json::<String>(&self.note()).map(HSTRING::from);
        let before = self.before.lock().unwrap().clone().or_else(saved).unwrap_or_default();
        let (Ok(policy), Ok(cable)) = (Policy::open(), cable()) else { return };
        for pid in pids {
            // Se o usuário já escolheu outra saída, fica a dele.
            if policy.get(*pid).is_ok_and(|now| now == cable) {
                let _ = policy.set(*pid, &before);
            }
        }
        if pids.iter().any(|p| policy.get(*p).is_ok_and(|now| now != cable)) {
            self.before.lock().unwrap().take();
            let _ = std::fs::remove_file(self.note());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::CLSCTX_ALL;

    fn playing_on_cable(pid: u32) -> bool {
        unsafe {
            let m: IAudioSessionManager2 = output::find(eRender, CABLE).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let all = m.GetSessionEnumerator().unwrap();
            (0..all.GetCount().unwrap()).any(|i| {
                let s: IAudioSessionControl2 = all.GetSession(i).unwrap().cast().unwrap();
                s.GetProcessId().is_ok_and(|p| p == pid) && s.GetState().unwrap() == AudioSessionStateActive
            })
        }
    }

    /// 23/12/2026: no modo sem Premium o som ia direto para o fone e nem o volume funcionava.
    /// Muda a saída deste processo de teste (não a do Spotify) e confere que o som padrão dele vai para o cabo.
    /// cargo test som_vai_para_o_cabo -- --ignored
    #[test]
    #[ignore]
    fn som_vai_para_o_cabo() {
        let me = [std::process::id()];
        let wanted = cable().unwrap();
        let policy = Policy::open().unwrap();
        // Som mudo na saída padrão, como o Spotify aberto: o Windows só conhece quem já abriu o áudio.
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        let open = || unsafe {
            let e: IMMDeviceEnumerator = windows::Win32::System::Com::CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap();
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 1_000_000, 0, &format, None).unwrap();
            c.Start().unwrap();
            c
        };
        assert_eq!(move_to(&policy, &me, &wanted), Ok(None), "sem áudio aberto ainda não há o que mudar, e não é erro");
        let _sound = open();
        assert_eq!(policy.get(me[0]).unwrap(), HSTRING::new());
        assert_eq!(move_to(&policy, &me, &wanted).unwrap(), Some(HSTRING::new()));
        assert_eq!(policy.get(me[0]).unwrap(), wanted);
        assert_eq!(move_to(&policy, &me, &wanted).unwrap(), None, "já está: não mexe");
        // Um som novo na saída "padrão" cai no cabo.
        let _moved = open();
        assert!(playing_on_cable(me[0]), "o som não foi para o cabo");

        // Fechar o Sintron devolve a saída, mesmo se a escolha tiver sobrado de outra vez (ele travou, ou foi feita à mão).
        let route = Route { name: "teste", before: Mutex::new(None), owed: "sintron-rota-teste.json" };
        assert_eq!(route.to_cable(&me), Ok(true));
        assert!(route.pending());
        // 27/12/2026: com o programa já fechado não dá para devolver. O Sintron lembra, e devolve da próxima vez.
        route.restore(&[]);
        assert!(route.pending(), "esqueceu de devolver");
        let next_time = Route { name: "teste", before: Mutex::new(None), owed: route.owed };
        next_time.restore(&me);
        assert!(!next_time.pending());
        assert_eq!(policy.get(me[0]).unwrap(), HSTRING::new(), "o programa ficaria mudo sem o Sintron");

        policy.set(me[0], &HSTRING::new()).unwrap();
        assert_eq!(policy.get(me[0]).unwrap(), HSTRING::new());
        eprintln!("processos do Spotify: {}, saída dele agora: {:?}", spotify_pids().len(), spotify_pids().first().map(|p| policy.get(*p)));
    }
}
