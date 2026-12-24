//! Small things each system does its own way.

use std::path::Path;
use std::process::Command;

use app_core::error::{AppError, Result};

/// The end of this build's file name in a release.
#[cfg(windows)]
pub const ASSET: &str = "windows-amd64-setup.exe";
#[cfg(target_os = "linux")]
pub const ASSET: &str = "linux-amd64";
#[cfg(target_os = "macos")]
pub const ASSET: &str = "macos-universal.dmg";

/// The computer's name, shown to the user in the panel's list of devices.
pub fn device_name() -> String {
    let name = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else if cfg!(target_os = "macos") {
        let asked = Command::new("/usr/sbin/scutil")
            .args(["--get", "ComputerName"])
            .output();
        asked.ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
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
    } else if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open")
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

/// Swaps the running app for the one in the downloaded disk image.
#[cfg(target_os = "macos")]
pub async fn install(file: &Path) -> Result<()> {
    let program = std::env::current_exe()?;
    // …/We1ssConnect.app/Contents/MacOS/we1ssconnect
    let app = program
        .ancestors()
        .nth(3)
        .filter(|a| a.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| AppError::other("the app is not in a bundle"))?;
    // macOS runs an app that was never moved from a download out of a read-only copy.
    if app.to_string_lossy().contains("/AppTranslocation/") {
        return Err(AppError::other("move We1ssConnect to Applications first"));
    }
    replace_app(file, app)
}

#[cfg(target_os = "macos")]
fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<()> {
    let output = Command::new(program).args(arguments).output()?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    Err(AppError::other(format!("{program}: {}", text.trim())))
}

#[cfg(target_os = "macos")]
fn replace_app(image: &Path, app: &Path) -> Result<()> {
    let volume = image.with_extension("volume");
    std::fs::create_dir_all(&volume)?;
    let quiet = ["attach", "-nobrowse", "-readonly", "-quiet", "-mountpoint"].map(std::ffi::OsStr::new);
    run(
        "/usr/bin/hdiutil",
        &[&quiet[..], &[volume.as_os_str(), image.as_os_str()]].concat(),
    )?;
    let (next, old) = (app.with_extension("new"), app.with_extension("old"));
    let _ = std::fs::remove_dir_all(&next);
    let _ = std::fs::remove_dir_all(&old);
    let copied = run(
        "/usr/bin/ditto",
        &[volume.join("We1ssConnect.app").as_os_str(), next.as_os_str()],
    );
    let _ = run(
        "/usr/bin/hdiutil",
        &["detach".as_ref(), "-force".as_ref(), volume.as_os_str()],
    );
    let _ = std::fs::remove_dir(&volume);
    copied?;
    std::fs::rename(app, &old)?;
    if let Err(err) = std::fs::rename(&next, app) {
        let _ = std::fs::rename(&old, app);
        return Err(err.into());
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_file(image);
    Ok(())
}

/// Swaps the running program for the downloaded one. The copy goes next to the
/// program first, so the final rename stays on one filesystem.
#[cfg(target_os = "linux")]
pub async fn install(file: &Path) -> Result<()> {
    replace(file, &program()?)
}

#[cfg(target_os = "linux")]
fn program() -> Result<std::path::PathBuf> {
    // After an update Linux adds a note to the path of the file that is running.
    let path = std::env::var_os("APPIMAGE").map_or_else(std::env::current_exe, |path| Ok(path.into()))?;
    let text = path.to_string_lossy();
    Ok(text.strip_suffix(" (deleted)").map_or_else(|| path.clone(), Into::into))
}

/// Starts the installed version once this process is gone: earlier, the new one would take us for a
/// second window and leave.
#[cfg(unix)]
pub fn start_after_us() -> Result<()> {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            r#"while kill -0 "$0" 2> /dev/null; do sleep 0.2; done; exec "$@""#,
        ])
        .arg(std::process::id().to_string());
    #[cfg(target_os = "macos")]
    command
        .arg("/usr/bin/open")
        .args(std::env::current_exe()?.ancestors().nth(3));
    #[cfg(target_os = "linux")]
    command.arg(program()?);
    command.process_group(0).spawn()?;
    Ok(())
}

#[cfg(target_os = "linux")]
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

    /// Mounts a disk image, so only CI asks for it.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn an_update_replaces_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let (fresh, app) = (
            dir.path().join("image/We1ssConnect.app"),
            dir.path().join("installed/We1ssConnect.app"),
        );
        for (bundle, version) in [(&fresh, "new"), (&app, "old")] {
            std::fs::create_dir_all(bundle).unwrap();
            std::fs::write(bundle.join("version"), version).unwrap();
        }
        let image = dir.path().join("update.dmg");
        let make = ["create", "-quiet", "-ov", "-volname", "W", "-srcfolder"].map(std::ffi::OsStr::new);
        let folder = dir.path().join("image");
        let arguments = [&make[..], &[folder.as_os_str(), image.as_os_str()]].concat();
        // hdiutil now and then finds its own scratch volume busy.
        let made = (0..5).any(|_| {
            let made = run("/usr/bin/hdiutil", &arguments);
            if made.is_err() {
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            made.is_ok()
        });
        assert!(made, "hdiutil made no image");
        replace_app(&image, &app).unwrap();
        assert_eq!(std::fs::read_to_string(app.join("version")).unwrap(), "new");
        let left = std::fs::read_dir(dir.path().join("installed")).unwrap().count();
        assert_eq!((left, image.exists()), (1, false));
    }

    #[cfg(target_os = "linux")]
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
