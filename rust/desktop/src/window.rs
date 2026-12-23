//! The window.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tauri::webview::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::app::App;

#[cfg(target_os = "macos")]
type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

const LABEL: &str = "main";

pub fn open(handle: &AppHandle, app: &Arc<App>) -> Result<(), Box<dyn Error>> {
    // The screens read the state while they load, before any answer could come back.
    let glass = has_glass();
    let mut snapshot = app.snapshot();
    snapshot["glass"] = glass.into();
    let mut script = format!("window.__WE1SS__ = {snapshot};");
    if std::env::var_os("WE1SSCONNECT_TRACE").is_some() {
        script += include_str!("trace.js");
    }
    let builder = WebviewWindowBuilder::new(handle, LABEL, WebviewUrl::default())
        .title("We1ssConnect")
        .inner_size(460.0, 860.0)
        .min_inner_size(380.0, 600.0)
        .background_color(Color(10, 10, 10, if glass { 0 } else { 255 }))
        .initialization_script(script)
        .on_page_load(|_, page| {
            if std::env::var_os("WE1SSCONNECT_TRACE").is_some() {
                eprintln!("page {:?} {}", page.event(), page.url());
            }
        })
        // Links open in the browser through open_url; the window never leaves the app.
        .on_navigation(|url| {
            matches!(
                (url.scheme(), url.host_str()),
                ("tauri", _) | (_, Some("tauri.localhost"))
            )
        });
    #[cfg(target_os = "macos")]
    let builder = if glass { on_glass(builder, app) } else { builder };
    let window = builder.build()?;
    // The close button hides the window to the tray; the connection stays until Quit. Without a
    // tray nothing could bring it back, so closing quits.
    let (hidden, app) = (window.clone(), app.clone());
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && app.platform.in_tray.load(Ordering::Relaxed)
        {
            api.prevent_close();
            let _ = hidden.hide();
        }
    });
    Ok(())
}

/// Whether this system has Liquid Glass: macOS 26 and newer.
#[cfg(target_os = "macos")]
fn has_glass() -> bool {
    let version = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output();
    let version = version.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    let major = version
        .ok()
        .and_then(|v| v.split('.').next()?.trim().parse::<u32>().ok());
    major.is_some_and(|major| major >= 26)
}

#[cfg(not(target_os = "macos"))]
fn has_glass() -> bool {
    false
}

/// The glass is always there; without transparency the page covers it with its own background.
#[cfg(target_os = "macos")]
fn on_glass<'a>(builder: Builder<'a>, app: &Arc<App>) -> Builder<'a> {
    use tauri::window::{Effect, EffectsBuilder};
    builder
        .transparent(true)
        .title_bar_style(tauri::TitleBarStyle::Transparent)
        .theme(theme(app))
        .effects(EffectsBuilder::new().effect(Effect::LiquidGlassRegular).build())
}

/// Glass is light or dark with the window, so the window follows the theme chosen in the app.
#[cfg(target_os = "macos")]
fn theme(app: &Arc<App>) -> Option<tauri::Theme> {
    match app.store.get().settings.theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" | "amoled" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub fn follow_theme(handle: &AppHandle, app: &Arc<App>) {
    if !has_glass() {
        return;
    }
    let (handle, app) = (handle.clone(), app.clone());
    let (mut changes, mut last) = (app.store.subscribe(), theme(&app));
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let next = theme(&app);
            if next != last
                && let Some(window) = handle.get_webview_window(LABEL)
            {
                let _ = window.set_theme(next);
            }
            last = next;
        }
    });
}

pub fn show(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
