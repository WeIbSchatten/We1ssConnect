//! Starts the helper as administrator for VPN mode.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use app_core::error::{AppError, Result};
use tokio::sync::oneshot;

use crate::client::{Helper, new_token};

/// The user said no to the administrator prompt.
pub const DECLINED: &str = "vpn-declined";
/// Linux without polkit's pkexec.
pub const NO_PKEXEC: &str = "vpn-no-pkexec";

const WAIT: Duration = Duration::from_secs(60);

/// Shows one UAC or polkit prompt and waits until the helper answers.
pub async fn launch(program: &Path, dir: &Path) -> Result<Helper> {
    let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let helper = Helper::new(port, new_token())?;
    let token_file = TokenFile::create(dir, helper.token())?;
    let arguments = [
        "--tun".into(),
        port.to_string(),
        token_file.0.to_string_lossy().into_owned(),
        std::process::id().to_string(),
    ];
    let mut exited = platform::run_as_admin(program, &arguments)?;
    let answered = async {
        while !helper.proven().await {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    };
    tokio::select! {
        () = answered => Ok(helper),
        code = &mut exited => Err(exit_error(cfg!(windows), code.unwrap_or(-1))),
        () = tokio::time::sleep(WAIT) => Err(AppError::other("the helper did not answer")),
    }
}

/// What the elevation step's exit status means: pkexec answers 126 when the dialog is dismissed
/// and 127 when the user is not authorized.
pub fn exit_error(windows: bool, code: i32) -> AppError {
    if !windows && matches!(code, 126 | 127) {
        return AppError::new(DECLINED, DECLINED);
    }
    AppError::other(format!("elevated helper failed with code {code}"))
}

/// Carries the token to the elevated side without showing it in the process list; gone once the
/// helper read it, and at the latest when the launch is over.
struct TokenFile(std::path::PathBuf);

impl TokenFile {
    fn create(dir: &Path, token: &str) -> Result<Self> {
        let path = dir.join("helper.token");
        match std::fs::remove_file(&path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = Self(path);
        options.open(&file.0)?.write_all(token.as_bytes())?;
        Ok(file)
    }
}

impl Drop for TokenFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Why VPN mode cannot run here, if it cannot.
pub fn unavailable() -> Option<&'static str> {
    platform::unavailable()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use super::*;

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    struct Process(HANDLE);
    // SAFETY: a process handle may be used from any thread.
    unsafe impl Send for Process {}

    impl Process {
        fn wait(self) -> i32 {
            let mut code = 0;
            // SAFETY: the handle came from ShellExecuteExW, is closed once, here, and `code` outlives the call.
            unsafe {
                WaitForSingleObject(self.0, INFINITE);
                GetExitCodeProcess(self.0, &mut code);
                CloseHandle(self.0);
            }
            code as i32
        }
    }

    pub fn run_as_admin(program: &Path, arguments: &[String]) -> Result<oneshot::Receiver<i32>> {
        // None of the arguments can hold a quote: numbers, a flag and a Windows path.
        let quoted: Vec<String> = arguments.iter().map(|a| format!("\"{a}\"")).collect();
        let (verb, file, parameters) = (wide("runas"), wide(program), wide(quoted.join(" ")));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: parameters.as_ptr(),
            nShow: SW_HIDE,
            hProcess: null_mut(),
            ..Default::default()
        };
        // SAFETY: the strings are zero-terminated and outlive the call; cbSize matches the struct.
        let (started, error) = unsafe { (ShellExecuteExW(&mut info), GetLastError()) };
        if started == 0 {
            return Err(match error {
                ERROR_CANCELLED => AppError::new(DECLINED, DECLINED),
                code => std::io::Error::from_raw_os_error(code as i32).into(),
            });
        }
        let (tell, exited) = oneshot::channel();
        let process = Process(info.hProcess);
        std::thread::spawn(move || tell.send(process.wait()));
        Ok(exited)
    }

    pub fn unavailable() -> Option<&'static str> {
        None
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    fn pkexec() -> Option<std::path::PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join("pkexec"))
            .find(|p| p.is_file())
    }

    pub fn run_as_admin(program: &Path, arguments: &[String]) -> Result<oneshot::Receiver<i32>> {
        let pkexec = pkexec().ok_or_else(|| AppError::new(NO_PKEXEC, NO_PKEXEC))?;
        let mut child = tokio::process::Command::new(pkexec)
            .arg(program)
            .args(arguments)
            .spawn()?;
        let (tell, exited) = oneshot::channel();
        tokio::spawn(async move { tell.send(child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1)) });
        Ok(exited)
    }

    pub fn unavailable() -> Option<&'static str> {
        pkexec().is_none().then_some(NO_PKEXEC)
    }
}
