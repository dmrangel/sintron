//! Processos filhos presos a um Job Object com KILL_ON_JOB_CLOSE: se o Sintron fechar ou travar,
//! o Windows mata o Edge do player e o CamillaDSP junto (nada fica órfão).

use std::process::{Child, Command};

/// Sem janela de console para os filhos (o app de release não tem console).
pub fn hide_console(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub struct Managed {
    pub child: Child,
    #[cfg(windows)]
    job: JobHandle,
}

impl Managed {
    pub fn spawn(cmd: &mut Command) -> Result<Self, String> {
        let child = cmd.spawn().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let job = job_for(&child)?;
        Ok(Self {
            child,
            #[cfg(windows)]
            job,
        })
    }

    /// Encerra e espera sair (a porta e os aparelhos de som ficam livres).
    pub fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// O processo que abrimos continua vivo? Para o Edge use `pids`: ele pode passar o trabalho para outro.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Todos os processos vivos do job: o que abrimos e os descendentes dele.
    #[cfg(windows)]
    pub fn pids(&self) -> Vec<u32> {
        use windows_sys::Win32::System::JobObjects::*;
        const MAX: usize = 256;
        #[repr(C)]
        struct List {
            assigned: u32,
            listed: u32,
            ids: [usize; MAX],
        }
        let mut l = List { assigned: 0, listed: 0, ids: [0; MAX] };
        let ok = unsafe {
            QueryInformationJobObject(
                self.job.0,
                JobObjectBasicProcessIdList,
                &mut l as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<List>() as u32,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 { vec![] } else { l.ids[..(l.listed as usize).min(MAX)].iter().map(|p| *p as u32).collect() }
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(windows)]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);
// O handle só é mantido aberto e fechado no Drop.
#[cfg(windows)]
unsafe impl Send for JobHandle {}

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        // Fechar o último handle do job mata todos os processos dele.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(windows)]
fn job_for(child: &Child) -> Result<JobHandle, String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err("CreateJobObjectW falhou".into());
        }
        let handle = JobHandle(job);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            return Err("SetInformationJobObject falhou".into());
        }
        if AssignProcessToJobObject(job, child.as_raw_handle() as _) == 0 {
            return Err("AssignProcessToJobObject falhou".into());
        }
        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um CamillaDSP ou um Edge órfão seguraria a porta e o som na próxima abertura.
    #[test]
    fn filho_e_neto_fecham_junto() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "ping -n 30 127.0.0.1"]).stdout(std::process::Stdio::null());
        let mut m = Managed::spawn(hide_console(&mut cmd)).unwrap();
        let until = |ok: &mut dyn FnMut() -> bool| (0..50).any(|_| ok() || { std::thread::sleep(std::time::Duration::from_millis(100)); false });
        assert!(until(&mut || m.pids().len() >= 2), "{:?}", m.pids());
        assert!(m.running());
        let pids = m.pids();
        drop(m);
        let alive = || crate::route::pids_of("ping.exe").into_iter().chain(crate::route::pids_of("cmd.exe")).any(|p| pids.contains(&p));
        assert!(until(&mut || !alive()), "sobrou processo");
    }
}
