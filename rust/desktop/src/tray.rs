//! The tray icon, on macOS the one in the menu bar: what is connected, and the menu to change it.

use std::error::Error;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use app_core::app::Platform;
use app_core::model::AUTO_ID;
use app_core::state::{Selection, State};
use app_core::tunnel::{ConnectionState, Status};
use serde_json::json;
use tauri::AppHandle;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tokio::sync::Notify;

use crate::app::App;
use crate::window;

const SERVER: &str = "server:";
const MAX_NAME: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    On,
    Off,
    Alert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    id: String,
    name: String,
    chosen: bool,
}

/// Everything the icon and its menu show. The menu is built anew only when this changes: a menu
/// that is replaced while open closes under the user's hand.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    look: Look,
    status: String,
    toggle: &'static str,
    servers: Vec<Choice>,
    servers_title: &'static str,
    open: &'static str,
    quit: &'static str,
}

impl Shown {
    fn of(state: &State, status: &Status) -> Self {
        let russian = state.settings.language != "en";
        let say = |ru: &'static str, en: &'static str| if russian { ru } else { en };
        let auto = say("Авто", "Auto");
        let pinned = match state.selection() {
            Selection::Pinned(server) => Some(server),
            Selection::Auto => None,
        };
        let (look, text, toggle) = match status.state {
            ConnectionState::Connected => {
                let server = pinned.map_or_else(|| auto.into(), |s| shorten(&s.name));
                let connected = say("Подключено", "Connected");
                (
                    Look::On,
                    format!("{connected} · {server}"),
                    say("Отключить", "Disconnect"),
                )
            }
            ConnectionState::Connecting => (
                Look::Off,
                say("Подключение…", "Connecting…").into(),
                say("Отменить", "Cancel"),
            ),
            ConnectionState::Blocked => (
                Look::Alert,
                say(
                    "Нет связи с сервером — интернет заблокирован",
                    "No connection to the server — internet blocked",
                )
                .into(),
                say("Отключить", "Disconnect"),
            ),
            ConnectionState::Error => (
                Look::Alert,
                say("Не удалось подключиться", "Could not connect").into(),
                say("Подключить", "Connect"),
            ),
            ConnectionState::Disconnected => (
                Look::Off,
                say("Не подключено", "Not connected").into(),
                say("Подключить", "Connect"),
            ),
        };
        let mut servers = Vec::new();
        if !state.profiles.is_empty() {
            servers.push(Choice {
                id: AUTO_ID.into(),
                name: auto.into(),
                chosen: pinned.is_none(),
            });
        }
        // Servers a company hides from its people stay hidden here too.
        servers.extend(state.visible_servers().map(|s| Choice {
            id: s.id.clone(),
            name: shorten(&s.name),
            chosen: pinned.is_some_and(|p| p.id == s.id),
        }));
        Self {
            look,
            status: text,
            toggle,
            servers,
            servers_title: say("Сервер", "Server"),
            open: say("Открыть We1ssConnect", "Open We1ssConnect"),
            quit: say("Выход", "Quit"),
        }
    }

    fn menu(&self, handle: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
        let item = |id: &str, text: &str| MenuItem::with_id(handle, id, literal(text), true, None::<&str>);
        let line = || PredefinedMenuItem::separator(handle);
        let menu = Menu::with_items(
            handle,
            &[
                &MenuItem::with_id(handle, "status", literal(&self.status), false, None::<&str>)?,
                &line()?,
                &item("toggle", self.toggle)?,
            ],
        )?;
        if !self.servers.is_empty() {
            let servers = Submenu::new(handle, self.servers_title, true)?;
            for s in &self.servers {
                let id = format!("{SERVER}{}", s.id);
                servers.append(&CheckMenuItem::with_id(
                    handle,
                    id,
                    literal(&s.name),
                    true,
                    s.chosen,
                    None::<&str>,
                )?)?;
            }
            menu.append(&servers)?;
        }
        menu.append_items(&[&line()?, &item("open", self.open)?, &item("quit", self.quit)?])?;
        Ok(menu)
    }
}

fn shorten(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= MAX_NAME {
        return name.into();
    }
    let start: String = name.chars().take(MAX_NAME - 1).collect();
    format!("{}…", start.trim_end())
}

/// A menu reads a lone "&" as the mark of a shortcut letter.
fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

/// macOS colours the icon itself, by the menu bar, and uses only its shape.
#[cfg(target_os = "macos")]
fn image(look: Look) -> Image<'static> {
    match look {
        Look::On => tauri::include_image!("icons/tray-mac.png"),
        Look::Off => tauri::include_image!("icons/tray-mac-off.png"),
        Look::Alert => tauri::include_image!("icons/tray-mac-alert.png"),
    }
}

#[cfg(not(target_os = "macos"))]
fn image(look: Look) -> Image<'static> {
    match look {
        Look::On => tauri::include_image!("icons/tray.png"),
        Look::Off => tauri::include_image!("icons/tray-off.png"),
        Look::Alert => tauri::include_image!("icons/tray-alert.png"),
    }
}

/// Puts the icon into the tray. False on a Linux without the AppIndicator library, whose loader
/// panics instead of returning an error.
pub fn add(handle: &AppHandle, app: &Arc<App>) -> bool {
    matches!(catch_unwind(AssertUnwindSafe(|| build(handle, app))), Ok(Ok(())))
}

fn build(handle: &AppHandle, app: &Arc<App>) -> Result<(), Box<dyn Error>> {
    let shown = Shown::of(&app.store.get(), &app.platform.session.status());
    // A click ticks the clicked server by itself, whatever comes of it.
    let clicked = Arc::new(Notify::new());
    let (shared, redraw) = (app.clone(), clicked.clone());
    #[cfg(target_os = "macos")]
    let icon = TrayIconBuilder::new().icon_templated(image(shown.look));
    #[cfg(not(target_os = "macos"))]
    let icon = TrayIconBuilder::new().icon(image(shown.look));
    let icon = icon
        .tooltip(tooltip(&shown))
        .menu(&shown.menu(handle)?)
        // In the menu bar of a Mac a click opens the menu; elsewhere it opens the window.
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|tray, event| {
            let left = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if left && !cfg!(target_os = "macos") {
                window::show(tray.app_handle());
            }
        })
        .on_menu_event(move |handle, event| match event.id.as_ref() {
            "open" => window::show(handle),
            "toggle" => toggle(handle.clone(), shared.clone()),
            "quit" => handle.exit(0),
            id => {
                if let Some(server) = id.strip_prefix(SERVER) {
                    choose(server.into(), shared.clone(), redraw.clone());
                }
            }
        })
        .build(handle)?;
    follow(handle.clone(), app, icon, shown, clicked);
    Ok(())
}

fn tooltip(shown: &Shown) -> String {
    format!("We1ssConnect\n{}", shown.status)
}

/// Keeps the icon and the menu up to date with the state and the connection.
fn follow(handle: AppHandle, app: &Arc<App>, icon: TrayIcon, mut shown: Shown, clicked: Arc<Notify>) {
    let (mut states, mut statuses) = (app.store.subscribe(), app.platform.session.subscribe());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let ticked = tokio::select! {
                Ok(()) = states.changed() => false,
                Ok(()) = statuses.changed() => false,
                () = clicked.notified() => true,
                else => return,
            };
            let next = Shown::of(&app.store.get(), &app.platform.session.status());
            if next == shown && !ticked {
                continue;
            }
            if let Ok(menu) = next.menu(&handle) {
                let _ = icon.set_menu(Some(menu));
            }
            let _ = icon.set_tooltip(Some(tooltip(&next)));
            if next.look != shown.look {
                #[cfg(target_os = "macos")]
                let _ = icon.set_icon_templated(Some(image(next.look)));
                #[cfg(not(target_os = "macos"))]
                let _ = icon.set_icon(Some(image(next.look)));
            }
            shown = next;
        }
    });
}

fn toggle(handle: AppHandle, app: Arc<App>) {
    tauri::async_runtime::spawn(async move {
        if app.is_active() {
            app.platform.session.stop().await;
        } else if app.connect().await.is_err() {
            // Nothing to connect to: the window says what to do.
            window::show(&handle);
        }
    });
}

/// As the servers screen does it: a running tunnel moves to the server without reconnecting.
fn choose(id: String, app: Arc<App>, redraw: Arc<Notify>) {
    tauri::async_runtime::spawn(async move {
        if app.call("select_server", json!({"id": id})).await.is_ok()
            && app.call("apply_selection", json!({})).await.is_ok()
        {
            app.platform.emit("server", id.into());
        }
        redraw.notify_one();
    });
}

#[cfg(test)]
mod tests {
    use app_core::model::{Profile, Server};

    use super::*;

    fn server(id: &str, name: &str) -> Server {
        serde_json::from_value(json!({"id": id, "name": name, "outbound": {}})).unwrap()
    }

    fn state(selected: &str, profiles: Vec<Profile>) -> State {
        State {
            profiles,
            selected_id: Some(selected.into()),
            ..State::default()
        }
    }

    fn own(servers: Vec<Server>) -> Profile {
        Profile {
            id: "own".into(),
            servers,
            ..Profile::default()
        }
    }

    fn status(state: ConnectionState) -> Status {
        Status { state, error: None }
    }

    fn names(shown: &Shown) -> Vec<(&str, bool)> {
        shown.servers.iter().map(|s| (s.name.as_str(), s.chosen)).collect()
    }

    #[test]
    fn a_connection_names_its_server_and_offers_to_end_it() {
        let state = state(
            "fi",
            vec![own(vec![server("de", "Германия"), server("fi", "Финляндия")])],
        );
        let shown = Shown::of(&state, &status(ConnectionState::Connected));
        assert_eq!(shown.look, Look::On);
        assert_eq!(shown.status, "Подключено · Финляндия");
        assert_eq!(shown.toggle, "Отключить");
        assert_eq!(
            names(&shown),
            [("Авто", false), ("Германия", false), ("Финляндия", true)]
        );
    }

    #[test]
    fn a_company_profile_shows_no_server_of_its_own() {
        let hidden = Profile {
            restricted: true,
            ..own(vec![server("secret", "vpn.company.example")])
        };
        let shown = Shown::of(&state("secret", vec![hidden]), &status(ConnectionState::Connected));
        assert_eq!(shown.status, "Подключено · Авто");
        assert_eq!(names(&shown), [("Авто", true)]);
    }

    #[test]
    fn a_blocked_internet_and_a_failed_connection_stand_out() {
        let state = state("fi", vec![own(vec![server("fi", "Финляндия")])]);
        let of = |at| {
            let shown = Shown::of(&state, &status(at));
            (shown.look, shown.toggle)
        };
        assert_eq!(of(ConnectionState::Blocked), (Look::Alert, "Отключить"));
        assert_eq!(of(ConnectionState::Error), (Look::Alert, "Подключить"));
        assert_eq!(of(ConnectionState::Connecting), (Look::Off, "Отменить"));
        assert_eq!(of(ConnectionState::Disconnected), (Look::Off, "Подключить"));
    }

    #[test]
    fn without_servers_there_is_nothing_to_choose_from() {
        let mut state = State::default();
        state.settings.language = "en".into();
        let shown = Shown::of(&state, &status(ConnectionState::Disconnected));
        assert_eq!(shown.status, "Not connected");
        assert!(shown.servers.is_empty());
    }

    #[test]
    fn a_long_name_is_cut_and_an_ampersand_stays_one() {
        assert_eq!(shorten(&"я".repeat(60)), format!("{}…", "я".repeat(47)));
        assert_eq!(literal("A & B"), "A && B");
    }
}
