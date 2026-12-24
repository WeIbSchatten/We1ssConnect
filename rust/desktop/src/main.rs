//! We1ssConnect for Windows and Linux: the app's screens in a Tauri window, the logic in
//! `app-core` and the connection in `engine`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod computer;
mod proxy;
mod system;
mod tray;
mod window;

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use app_core::state::Store;
use engine::session::Session;
use tauri::{Emitter, Manager, RunEvent};

use crate::app::{App, Desktop};
use crate::computer::Computer;

const CHECK_EVERY: Duration = Duration::from_secs(5);

/// Where every version kept its data; a test run names another folder.
fn data_dir() -> Result<PathBuf, Box<dyn Error>> {
    let named = std::env::var_os("WE1SSCONNECT_DATA").map(PathBuf::from);
    let dir = named
        .or_else(|| Some(dirs::config_dir()?.join("We1ssConnect")))
        .ok_or("no folder for settings")?;
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(dir)
}

fn setup(handle: &tauri::AppHandle) -> Result<(), Box<dyn Error>> {
    let dir = data_dir()?;
    let store = Arc::new(Store::open(dir.join("store.json"))?);
    if let Some(language) = sys_locale::get_locale() {
        store.start_in(&language);
    }
    let computer = Computer::new(computer::core_program(&dir)?, dir.clone(), store.clone());
    let helper_died = computer.recover();
    let session = Session::new(computer, CHECK_EVERY);
    if helper_died && cfg!(target_os = "linux") {
        session.report("vpn-stale");
    }
    let geo_dir = dir.join("geo");
    let desktop = Desktop {
        session,
        geo_dir: geo_dir.clone(),
        handle: handle.clone(),
        in_tray: AtomicBool::new(false),
    };
    let app = Arc::new(App::new(desktop, store, geo_dir, env!("CARGO_PKG_VERSION"))?);
    forward_changes(handle, &app);
    window::open(handle, &app)?;
    #[cfg(target_os = "macos")]
    window::follow_theme(handle, &app);
    app.platform.in_tray.store(tray::add(handle, &app), Ordering::Relaxed);
    handle.manage(app);
    #[cfg(unix)]
    quit_when_told(handle.clone());
    Ok(())
}

/// A logout, an uninstall or an update asks with a signal; leaving at once would leave the system
/// proxy pointing at nobody.
#[cfg(unix)]
fn quit_when_told(handle: tauri::AppHandle) {
    use tokio::signal::unix::{SignalKind, signal};
    tauri::async_runtime::spawn(async move {
        let (Ok(mut ended), Ok(mut interrupted)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt()))
        else {
            return;
        };
        tokio::select! { _ = ended.recv() => {}, _ = interrupted.recv() => {} }
        handle.exit(0);
    });
}

/// Tells the window about every change of the state and the connection.
fn forward_changes(handle: &tauri::AppHandle, app: &Arc<App>) {
    let (mut changes, window, shared) = (app.store.subscribe(), handle.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let _ = window.emit("state", shared.store.get().view());
        }
    });
    let (mut statuses, window) = (app.platform.session.subscribe(), handle.clone());
    tauri::async_runtime::spawn(async move {
        while statuses.changed().await.is_ok() {
            let status = statuses.borrow_and_update().clone();
            let _ = window.emit("status", status);
        }
    });
}

/// WebKitGTK's GPU path leaves the window empty on NVIDIA's driver and without a GPU; these screens
/// do not need it. The user's own choice in the environment wins.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn draw_without_gpu_buffers() {
    const SWITCH: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(SWITCH).is_none() {
        // SAFETY: called first in main, while no other thread can read the environment.
        unsafe { std::env::set_var(SWITCH, "1") };
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    draw_without_gpu_buffers();
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| window::show(handle)))
        .invoke_handler(tauri::generate_handler![
            app::call,
            app::open_url,
            app::trace,
            app::vpn_mode_available,
        ])
        .setup(|app| setup(app.handle()))
        .build(tauri::generate_context!());
    let running = match built {
        Ok(running) => running,
        Err(err) => {
            eprintln!("We1ssConnect did not start: {err}");
            std::process::exit(1);
        }
    };
    running.run(|handle, event| {
        // A click on the Dock icon brings back the window that the close button hid.
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            window::show(handle);
        }
        // The last chance to give the system proxy and the routes back.
        if let (RunEvent::Exit, Some(app)) = (event, handle.try_state::<Arc<App>>()) {
            tauri::async_runtime::block_on(app.platform.session.stop());
        }
    });
}
