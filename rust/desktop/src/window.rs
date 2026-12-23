//! The window.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::Ordering;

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
