//! The helper as a child process of the app.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use app_core::error::{AppError, Result};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

use crate::client::{Helper, new_token};

/// Console programs must not flash a window.
pub fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = command;
}

/// The user's own helper. It starts on first use and again if it died; it leaves by itself when
/// the app is gone, because its standard input closes.
pub struct LocalHelper {
    program: PathBuf,
    started: Mutex<Option<(Child, Helper)>>,
}

impl LocalHelper {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            started: Mutex::new(None),
        }
    }

    pub async fn get(&self) -> Result<Helper> {
        let mut started = self.started.lock().await;
        if let Some((child, helper)) = started.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            return Ok(helper.clone());
        }
        let (child, helper) = spawn(&self.program).await?;
        *started = Some((child, helper.clone()));
        Ok(helper)
    }

    /// Ends the process now; the next use starts a new one.
    pub async fn kill(&self) {
        if let Some((mut child, _)) = self.started.lock().await.take() {
            let _ = child.kill().await;
        }
    }
}

async fn spawn(program: &Path) -> Result<(Child, Helper)> {
    let failed = |what: &str| AppError::other(format!("the Xray process {what}"));
    let mut command = Command::new(program);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    hide_window(&mut command);
    let mut child = command
        .spawn()
        .map_err(|err| failed(&format!("did not start: {err}")))?;
    let token = new_token();
    let input = child.stdin.as_mut().ok_or_else(|| failed("has no input"))?;
    input.write_all(format!("{token}\n").as_bytes()).await?;
    input.flush().await?;
    let output = child.stdout.take().ok_or_else(|| failed("has no output"))?;
    let mut line = String::new();
    let mut output = BufReader::new(output);
    timeout(Duration::from_secs(20), output.read_line(&mut line))
        .await
        .map_err(|_| failed("did not answer"))??;
    // Xray logs there too: a closed pipe would end the process on Linux, a full one would stall it.
    tokio::spawn(async move { tokio::io::copy(&mut output, &mut tokio::io::sink()).await });
    let port = line.trim().parse().map_err(|_| failed("did not report its port"))?;
    Ok((child, Helper::new(port, token)?))
}
