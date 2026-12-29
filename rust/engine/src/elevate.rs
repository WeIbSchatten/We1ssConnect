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
    let mut exited = run_as_admin(program, arguments.into(), Window::Hidden).await?;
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

/// How Windows opens the program's window. Other systems have no such choice.
#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Window {
    /// The helper has none to show.
    Hidden,
    Shown,
}

/// The prompt blocks its thread until the user answers, which can take a minute.
async fn run_as_admin(program: &Path, arguments: Vec<String>, window: Window) -> Result<oneshot::Receiver<i32>> {
    let program = program.to_path_buf();
    let started = tokio::task::spawn_blocking(move || platform::run_as_admin(&program, &arguments, window));
    started.await.map_err(AppError::other)?
}

/// Starts a program that needs administrator rights, such as an installer. An error means it did
/// not start, for one because the user said no.
pub async fn open_as_admin(program: &Path) -> Result<()> {
    run_as_admin(program, Vec::new(), Window::Shown).await.map(drop)
}

/// pkexec's exit status for a dismissed dialog.
const DISMISSED: i32 = 126;

/// What the elevation step's exit status means: pkexec answers 126 when the dialog is dismissed
/// and 127 when the user is not authorized.
pub fn exit_error(windows: bool, code: i32) -> AppError {
    if !windows && matches!(code, DISMISSED | 127) {
        return AppError::new(DECLINED, DECLINED);
    }
    AppError::other(format!("elevated helper failed with code {code}"))
}

const TOKEN_SUFFIX: &str = ".token";

/// Removes token files a crash during a prompt left behind.
pub fn remove_old_tokens(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().ends_with(TOKEN_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Carries the token to the elevated side without showing it in the process list; gone once the
/// helper read it, and at the latest when the launch is over.
struct TokenFile(std::path::PathBuf);

impl TokenFile {
    fn create(dir: &Path, token: &str) -> Result<Self> {
        // A name of its own: two prompts can be open at once.
        let path = dir.join(format!("helper-{}{TOKEN_SUFFIX}", &new_token()[..16]));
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
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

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

    pub fn run_as_admin(program: &Path, arguments: &[String], window: Window) -> Result<oneshot::Receiver<i32>> {
        // None of the arguments can hold a quote: numbers, a flag and a Windows path.
        let quoted: Vec<String> = arguments.iter().map(|a| format!("\"{a}\"")).collect();
        let (verb, file, parameters) = (wide("runas"), wide(program), wide(quoted.join(" ")));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: parameters.as_ptr(),
            nShow: match window {
                Window::Hidden => SW_HIDE,
                Window::Shown => SW_SHOWNORMAL,
            },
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

#[cfg(target_os = "macos")]
mod platform {
    use std::process::Stdio;

    use super::*;

    /// The password prompt is AppleScript's. It ends with error -128 when the user cancels.
    pub fn run_as_admin(program: &Path, arguments: &[String], _: Window) -> Result<oneshot::Receiver<i32>> {
        let mut command = tokio::process::Command::new("/usr/bin/osascript");
        command
            .args(["-e", &super::admin_script(program, arguments)])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let child = command.spawn()?;
        let (tell, exited) = oneshot::channel();
        tokio::spawn(async move {
            let code = match child.wait_with_output().await {
                Ok(out) if String::from_utf8_lossy(&out.stderr).contains("-128") => super::DISMISSED,
                Ok(out) => out.status.code().unwrap_or(-1),
                Err(_) => -1,
            };
            tell.send(code)
        });
        Ok(exited)
    }

    pub fn unavailable() -> Option<&'static str> {
        None
    }
}

/// An AppleScript that runs a program as administrator. Xray's log can name servers, so it goes
/// nowhere.
#[cfg(any(target_os = "macos", test))]
fn admin_script(program: &Path, arguments: &[String]) -> String {
    let shell = |word: &str| format!("'{}'", word.replace('\'', r"'\''"));
    let words: Vec<String> = std::iter::once(shell(&program.to_string_lossy()))
        .chain(arguments.iter().map(|a| shell(a)))
        .collect();
    let line = format!("exec {} > /dev/null 2>&1", words.join(" "));
    let quoted = line.replace('\\', r"\\").replace('"', "\\\"");
    format!("do shell script \"{quoted}\" with prompt \"We1ssConnect\" with administrator privileges")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_cannot_break_out_of_the_administrator_command() {
        let script = admin_script(
            Path::new(r#"/Users/o'neil/a "b" \c/core"#),
            &["--tun".into(), "$(id)".into()],
        );
        assert_eq!(
            script,
            r#"do shell script "exec '/Users/o'\\''neil/a \"b\" \\c/core' '--tun' '$(id)' > /dev/null 2>&1" with prompt "We1ssConnect" with administrator privileges"#
        );
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::process::Stdio;

    use super::*;

    fn pkexec() -> Option<std::path::PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join("pkexec"))
            .find(|p| p.is_file())
    }

    pub fn run_as_admin(program: &Path, arguments: &[String], _: Window) -> Result<oneshot::Receiver<i32>> {
        let pkexec = pkexec().ok_or_else(|| AppError::new(NO_PKEXEC, NO_PKEXEC))?;
        // Xray's log can name servers: it must not end up in the session's journal.
        let mut command = tokio::process::Command::new(pkexec);
        command
            .arg(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = command.spawn()?;
        let (tell, exited) = oneshot::channel();
        tokio::spawn(async move { tell.send(child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1)) });
        Ok(exited)
    }

    pub fn unavailable() -> Option<&'static str> {
        pkexec().is_none().then_some(NO_PKEXEC)
    }
}
