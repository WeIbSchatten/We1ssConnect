//! The window and the tray icon.

use std::error::Error;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::app::App;

const LABEL: &str = "main";

pub fn open(handle: &AppHandle, app: &Arc<App>) -> Result<(), Box<dyn Error>> {
    // The screens read the state while they load, before any answer could come back.
    let mut script = format!("window.__WE1SS__ = {};", app.snapshot());
    if std::env::var_os("WE1SSCONNECT_TRACE").is_some() {
        script += include_str!("trace.js");
    }
    let window = WebviewWindowBuilder::new(handle, LABEL, WebviewUrl::default())
        .title("We1ssConnect")
        .inner_size(460.0, 860.0)
        .min_inner_size(380.0, 600.0)
        .background_color(Color(10, 10, 10, 255))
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
        })
        .build()?;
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

pub fn show(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Puts the icon into the tray. False on a Linux without the AppIndicator library, whose loader
/// panics instead of returning an error.
pub fn tray(handle: &AppHandle, app: &Arc<App>) -> bool {
    matches!(catch_unwind(AssertUnwindSafe(|| add_tray(handle, app))), Ok(Ok(())))
}

fn add_tray(handle: &AppHandle, app: &Arc<App>) -> Result<(), Box<dyn Error>> {
    let russian = app.store.get().settings.language != "en";
    let label = |ru: &'static str, en: &'static str| if russian { ru } else { en };
    let item = |id: &str, text: &str| MenuItem::with_id(handle, id, text, true, None::<&str>);
    let menu = Menu::with_items(
        handle,
        &[
            &item("open", label("Открыть", "Open"))?,
            &item("toggle", label("Подключить / отключить", "Connect / disconnect"))?,
            &PredefinedMenuItem::separator(handle)?,
            &item("quit", label("Выход", "Quit"))?,
        ],
    )?;
    let shared = app.clone();
    TrayIconBuilder::new()
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip("We1ssConnect")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            let left = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if left {
                show(tray.app_handle());
            }
        })
        .on_menu_event(move |handle, event| match event.id.as_ref() {
            "open" => show(handle),
            "toggle" => toggle(handle.clone(), shared.clone()),
            "quit" => handle.exit(0),
            _ => {}
        })
        .build(handle)?;
    Ok(())
}

fn toggle(handle: AppHandle, app: Arc<App>) {
    tauri::async_runtime::spawn(async move {
        if app.is_active() {
            app.platform.session.stop().await;
        } else if app.connect().await.is_err() {
            // Nothing to connect to: the window says what to do.
            show(&handle);
        }
    });
}
