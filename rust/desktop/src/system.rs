//! Small things each system does its own way.

use std::path::Path;
use std::process::Command;

use app_core::error::{AppError, Result};

/// The end of this build's file name in a release.
#[cfg(windows)]
pub const ASSET: &str = "windows-amd64-setup.exe";
#[cfg(not(windows))]
pub const ASSET: &str = "linux-amd64";

/// The computer's name, shown to the user in the panel's list of devices.
pub fn device_name() -> String {
    let name = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/etc/hostname").ok()
    };
    name.map(|n| n.trim().to_string()).unwrap_or_default()
}

/// Hands a link to the system, so tg:// links reach the Telegram app.
pub fn open_external(url: &str) -> Result<()> {
    if !["https://", "http://", "tg://"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        return Err(AppError::other("this link cannot be opened"));
    }
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    command.arg(url).spawn()?;
    Ok(())
}

/// Starts the downloaded installer, which needs administrator rights.
#[cfg(windows)]
pub async fn install(file: &Path) -> Result<()> {
    engine::elevate::open_as_admin(file).await
}

/// Swaps the running program for the downloaded one and starts it. The copy goes next to the
/// program first, so the final rename stays on one filesystem.
#[cfg(not(windows))]
pub async fn install(file: &Path) -> Result<()> {
    let program = std::env::var_os("APPIMAGE").map_or_else(std::env::current_exe, |path| Ok(path.into()))?;
    replace(file, &program)?;
    Command::new(program).spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn replace(file: &Path, program: &Path) -> Result<()> {
    let next = program.with_added_extension("new");
    let cannot = |err: std::io::Error| AppError::other(format!("cannot replace {}: {err}", program.display()));
    std::fs::copy(file, &next).map_err(cannot)?;
    std::fs::set_permissions(&next, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(cannot)?;
    std::fs::rename(&next, program).map_err(cannot)?;
    let _ = std::fs::remove_file(file);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_telegram_links_are_opened() {
        for url in [
            "file:///C:/Windows/System32/calc.exe",
            "calc.exe",
            "javascript:alert(1)",
            "ms-settings:",
            "",
        ] {
            assert!(open_external(url).is_err(), "{url}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn an_update_replaces_the_program_and_can_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (file, program) = (dir.path().join("download"), dir.path().join("we1ssconnect"));
        std::fs::write(&file, "new").unwrap();
        std::fs::write(&program, "old").unwrap();
        replace(&file, &program).unwrap();
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
        assert_eq!(std::fs::metadata(&program).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
