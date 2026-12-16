//! What the window can ask for. The window draws the screens; every decision is made here.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use app_core::config::{
    PING_URL, build_ping_config, build_vpn_config, server_endpoint, server_id_from_tag, server_tag,
};
use app_core::error::{AppError, Result};
use app_core::geo::{self, Readiness, Sources};
use app_core::model::{AUTO_ID, DesktopMode, PingMode, Server, Settings};
use app_core::state::{Selection, State as Saved, Store};
use app_core::subscription::{self, RefreshFailure};
use app_core::updater::{self, Update};
use app_core::{net, now_ms, portal};
use engine::client::Helper;
use engine::desktop_config::{Inbounds, Os, desktop_config};
use engine::elevate;
use engine::ping::measure;
use engine::session::{Connect, ConnectionState, Engine, Session};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, State};

use crate::computer::{Computer, this_os};
use crate::system;

/// Who tells the exit address; each goes through the tunnel.
const IP_SERVICES: [&str; 2] = ["https://api.ip.sb/geoip", "https://ipwho.is/"];
const PING_LIMIT: Duration = Duration::from_secs(3);
/// libXray measures at most five configs per call.
const PING_BATCH: usize = 5;
const PING_SECONDS: u64 = 5;

pub struct App {
    pub store: Arc<Store>,
    pub session: Session<Computer>,
    http: reqwest::Client,
    geo_dir: PathBuf,
    sources: Sources,
    /// The release the last check found: the only one that can be installed.
    update: Mutex<Option<Update>>,
    /// The tray icon is there, so the window can hide.
    pub in_tray: AtomicBool,
}

type Shared<'a> = State<'a, Arc<App>>;

impl App {
    pub fn new(store: Arc<Store>, session: Session<Computer>, dir: PathBuf) -> Result<Self> {
        Ok(Self {
            store,
            session,
            http: net::client(env!("CARGO_PKG_VERSION"))?,
            geo_dir: dir.join("geo"),
            sources: Sources::default(),
            update: Mutex::new(None),
            in_tray: AtomicBool::new(false),
        })
    }

    /// Everything the window draws from.
    pub fn snapshot(&self) -> Value {
        json!({
            "state": self.store.get().view(),
            "status": self.session.status(),
            "geoUpdatedAt": geo::updated_at(&self.geo_dir),
            "platform": system::ASSET,
            "version": env!("CARGO_PKG_VERSION"),
        })
    }

    pub fn is_active(&self) -> bool {
        !matches!(
            self.session.status().state,
            ConnectionState::Disconnected | ConnectionState::Error
        )
    }

    async fn update_geo(&self, settings: &Settings) -> Result<i64> {
        geo::update(&self.store, &self.http, &self.geo_dir, &self.sources, settings).await
    }

    /// Whether the rule files are there; old ones serve now and are refreshed in the background.
    async fn ensure_geo(self: &Arc<Self>, settings: &Settings) -> bool {
        match geo::readiness(&self.store, &self.geo_dir, &self.sources, settings, now_ms()) {
            Readiness::Ready => true,
            Readiness::Missing => self.update_geo(settings).await.is_ok(),
            Readiness::Stale => {
                let (app, settings) = (self.clone(), settings.clone());
                tauri::async_runtime::spawn(async move { app.update_geo(&settings).await });
                true
            }
        }
    }

    /// Connects in the background; the outcome arrives as a status. False means the tunnel goes
    /// up without the rules that need geo files.
    pub async fn connect(self: &Arc<Self>, window: &AppHandle) -> Result<bool> {
        let turn = self.session.reserve();
        if self.store.get().servers().is_empty() {
            return Err(AppError::new("no_servers_yet", "no servers"));
        }
        let geo = self.ensure_geo(&self.store.get().settings).await;
        // The rule files can take a while; what the user changed meanwhile counts.
        let state = self.store.get();
        let settings = &state.settings;
        let inbounds = match settings.desktop_mode {
            DesktopMode::Proxy => Inbounds::Proxy,
            DesktopMode::Vpn => Inbounds::Tun {
                os: this_os().await,
                ipv6: settings.ipv6,
            },
        };
        if matches!(
            inbounds,
            Inbounds::Tun {
                os: Os::Linux { resolved: false },
                ..
            }
        ) {
            let _ = window.emit("warning", "dnsMayLeak");
        }
        let request = connection(&state, geo, &self.geo_dir, inbounds)?;
        let session = self.session.clone();
        tauri::async_runtime::spawn(async move { session.start_as(turn, request).await });
        Ok(geo)
    }
}

fn connection(state: &Saved, geo: bool, geo_dir: &std::path::Path, inbounds: Inbounds) -> Result<Connect> {
    let (fallback, target) = match state.selection() {
        Selection::Pinned(server) => (Some(server), server_tag(&server.id)),
        Selection::Auto => (state.fastest(), String::new()),
    };
    let fallback = fallback.ok_or_else(|| AppError::new("no_servers_yet", "no servers"))?;
    let shared = build_vpn_config(&state.servers(), fallback, &state.settings, geo);
    Ok(Connect {
        config: desktop_config(shared, geo_dir, inbounds),
        target,
        mode: state.settings.desktop_mode,
        kill_switch: state.settings.kill_switch,
    })
}

/// An outbound tag as the window may see it: a hidden server is only a number, which is enough
/// to notice that the balancer moved.
fn shown_tag(state: &Saved, tag: &str) -> String {
    let Some(id) = server_id_from_tag(tag) else {
        return String::new();
    };
    if state.visible_servers().any(|s| s.id == id) {
        return tag.into();
    }
    state
        .servers()
        .iter()
        .position(|s| s.id == id)
        .map_or_else(String::new, |i| format!("hidden-{i}"))
}

/// The observatory's report without hidden servers.
fn shown_observation(state: &Saved, report: &Value) -> Value {
    let tags: Vec<String> = state.visible_servers().map(|s| server_tag(&s.id)).collect();
    let rows = report
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| tags.iter().any(|t| row["tag"] == t.as_str()));
    rows.map(|row| json!({"tag": row["tag"], "alive": row["alive"], "delay": row["delay"]}))
        .collect()
}

async fn direct_pings(servers: &[Server]) -> BTreeMap<String, i64> {
    let targets = servers.iter().map(|s| server_endpoint(&s.outbound)).collect();
    servers
        .iter()
        .map(|s| s.id.clone())
        .zip(measure(targets, PING_LIMIT).await)
        .collect()
}

#[tauri::command]
pub fn snapshot(app: Shared<'_>) -> Value {
    app.snapshot()
}

#[tauri::command]
pub fn select_server(app: Shared<'_>, id: &str) -> Result<()> {
    app.store.update(|s| {
        if id == AUTO_ID || s.visible_servers().any(|x| x.id == id) {
            s.selected_id = Some(id.into());
        }
    })
}

/// Settings the window changed; one it got wrong changes nothing.
#[tauri::command]
pub fn update_settings(app: Shared<'_>, patch: Map<String, Value>) -> Result<()> {
    let mut settings = json!(app.store.get().settings);
    for (key, value) in patch {
        settings[key] = value;
    }
    let settings: Settings = serde_json::from_value(settings).map_err(AppError::other)?;
    app.store.update(|s| s.settings = settings)
}

#[tauri::command]
pub fn remove_server(app: Shared<'_>, id: &str) -> Result<()> {
    app.store.update(|s| s.remove_server(id))
}

#[tauri::command]
pub async fn remove_profile(app: Shared<'_>, id: String) -> Result<()> {
    portal::remove_profile(&app.store, &app.http, &id).await
}

#[tauri::command]
pub async fn add_from_text(app: Shared<'_>, text: String, name: Option<String>, group_name: String) -> Result<usize> {
    let links = app.session.system().tools().await?;
    subscription::add_from_text(&app.store, &app.http, &links, &text, name.as_deref(), &group_name).await
}

/// What the window gets from a login: the id of the saved profile, or a login that waits for a code.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginAnswer {
    Id(String),
    Held(portal::HeldLogin),
}

/// Logs in with a password, which goes nowhere but to the server.
#[tauri::command]
pub async fn login(
    app: Shared<'_>,
    address: String,
    login: String,
    password: String,
    language: String,
) -> Result<LoginAnswer> {
    let links = app.session.system().tools().await?;
    let credentials = portal::Credentials {
        address: &address,
        login: &login,
        password: &password,
        language: &language,
    };
    let step = portal::login(&app.store, &app.http, &links, credentials, &system::device_name()).await?;
    Ok(match step {
        portal::LoginStep::Done(profile) => LoginAnswer::Id(profile.id),
        portal::LoginStep::Held(held) => LoginAnswer::Held(held),
    })
}

/// Ends a held login and returns the id of the profile.
#[tauri::command]
pub async fn verify_login(app: Shared<'_>, held: portal::HeldLogin, code: String) -> Result<String> {
    let links = app.session.system().tools().await?;
    Ok(portal::verify(&app.store, &app.http, &links, &held, &code).await?.id)
}

#[tauri::command]
pub async fn resend_login_code(app: Shared<'_>, held: portal::HeldLogin) -> Result<()> {
    portal::resend(&app.http, &held).await
}

#[tauri::command]
pub async fn refresh_profile(app: Shared<'_>, id: String) -> Result<()> {
    let links = app.session.system().tools().await?;
    subscription::refresh(&app.store, &app.http, &links, &id).await
}

#[tauri::command]
pub async fn refresh_all(app: Shared<'_>) -> Result<Vec<RefreshFailure>> {
    let links = app.session.system().tools().await?;
    Ok(subscription::refresh_all(&app.store, &app.http, &links).await)
}

#[tauri::command]
pub async fn refresh_stale(app: Shared<'_>) -> Result<()> {
    if app.store.get().profiles.iter().any(|p| p.url.is_some()) {
        let links = app.session.system().tools().await?;
        subscription::refresh_stale(&app.store, &app.http, &links, now_ms()).await;
    }
    Ok(())
}

/// A server as a share link (vless://…). Hidden servers have none.
#[tauri::command]
pub async fn share_link(app: Shared<'_>, id: String) -> Result<String> {
    let state = app.store.get();
    let server = state
        .visible_servers()
        .find(|s| s.id == id)
        .ok_or_else(|| AppError::other("no such server"))?;
    let mut outbound = server.outbound.clone();
    outbound["tag"] = server.name.clone().into();
    app.session.system().tools().await?.share_link(outbound).await
}

#[tauri::command]
pub async fn connect(window: AppHandle, app: Shared<'_>) -> Result<bool> {
    app.connect(&window).await
}

#[tauri::command]
pub async fn disconnect(app: Shared<'_>) -> Result<()> {
    app.session.stop().await;
    Ok(())
}

/// Applies the chosen server to the running tunnel without reconnecting, unless the kill switch
/// holds a tunnel that has no servers.
#[tauri::command]
pub async fn apply_selection(window: AppHandle, app: Shared<'_>) -> Result<()> {
    if !app.is_active() {
        return Ok(());
    }
    let target = match app.store.get().selection() {
        Selection::Pinned(server) => server_tag(&server.id),
        Selection::Auto => String::new(),
    };
    if !app.session.set_target(&target).await? {
        app.connect(&window).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_kill_switch(app: Shared<'_>, on: bool) -> Result<()> {
    app.store.update(|s| s.settings.kill_switch = on)?;
    app.session.set_kill_switch(on).await;
    Ok(())
}

#[tauri::command]
pub fn vpn_mode_available() -> Value {
    let reason = elevate::unavailable();
    json!({"ok": reason.is_none(), "reason": reason.unwrap_or_default()})
}

async fn running(app: &App) -> Result<(Helper, DesktopMode)> {
    app.session
        .current()
        .await
        .ok_or_else(|| AppError::other("not connected"))
}

#[tauri::command]
pub async fn traffic(app: Shared<'_>) -> Result<Value> {
    running(&app).await?.0.traffic().await
}

#[tauri::command]
pub async fn observation(app: Shared<'_>) -> Result<Value> {
    let report = running(&app).await?.0.observation().await?;
    Ok(shown_observation(&app.store.get(), &report))
}

#[tauri::command]
pub async fn balancer_target(app: Shared<'_>) -> Result<String> {
    let tag = running(&app).await?.0.balancer_target().await?;
    Ok(shown_tag(&app.store.get(), &tag))
}

/// What an address service says about the tunnel's exit; `service` is its number in the list.
#[tauri::command]
pub async fn exit_ip(app: Shared<'_>, service: usize) -> Result<Value> {
    let url = IP_SERVICES
        .get(service)
        .ok_or_else(|| AppError::other("no such service"))?;
    let (helper, mode) = running(&app).await?;
    let body = match mode {
        DesktopMode::Proxy => helper.http_get(url, 8000).await?,
        // The system's routes lead into the TUN.
        DesktopMode::Vpn => {
            net::request(&app.http, reqwest::Method::GET, url, net::Request::default())
                .await?
                .body
        }
    };
    serde_json::from_str(&body).map_err(AppError::other)
}

/// Delays to the visible servers' own addresses, for the live list.
#[tauri::command]
pub async fn server_pings(app: Shared<'_>) -> Result<BTreeMap<String, i64>> {
    let servers: Vec<Server> = app.store.get().visible_servers().cloned().collect();
    Ok(direct_pings(&servers).await)
}

/// Measures every server and saves the delays: to the server itself, or through it.
#[tauri::command]
pub async fn ping_all(app: Shared<'_>) -> Result<()> {
    let state = app.store.get();
    let servers = state.servers();
    if state.settings.ping_mode == PingMode::Server {
        let pings = direct_pings(&servers).await;
        return app.store.update(|s| s.set_pings(&pings));
    }
    if app.is_active() {
        return Err(AppError::new("ping_stop_first", "disconnect first"));
    }
    let tools = app.session.system().tools().await?;
    for batch in servers.chunks(PING_BATCH) {
        let configs: Vec<Value> = batch
            .iter()
            .map(|s| build_ping_config(&s.outbound, &state.settings))
            .collect();
        let delays = tools.ping(&configs, PING_URL, PING_SECONDS).await?;
        let delays = delays.into_iter().chain(std::iter::repeat(-1));
        let pings = batch.iter().map(|s| s.id.clone()).zip(delays).collect();
        app.store.update(|s| s.set_pings(&pings))?;
    }
    Ok(())
}

#[tauri::command]
pub fn geo_updated_at(app: Shared<'_>) -> i64 {
    geo::updated_at(&app.geo_dir)
}

#[tauri::command]
pub async fn update_geo(app: Shared<'_>) -> Result<i64> {
    app.update_geo(&app.store.get().settings).await
}

#[tauri::command]
pub async fn check_update(app: Shared<'_>) -> Result<Option<Update>> {
    let found = updater::check(&app.http, updater::LATEST, env!("CARGO_PKG_VERSION"), system::ASSET).await?;
    *app.update.lock().unwrap_or_else(PoisonError::into_inner) = found.clone();
    Ok(found)
}

/// Downloads the release the last check found and starts it; the app quits so it can be replaced.
#[tauri::command]
pub async fn install_update(window: AppHandle, app: Shared<'_>) -> Result<()> {
    let found = app.update.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let update = found.ok_or_else(|| AppError::other("no update was found"))?;
    let name = format!(
        "we1ssconnect-{}-{}",
        update.version.replace(['/', '\\'], "_"),
        system::ASSET
    );
    let target = std::env::temp_dir().join(name);
    let progress = |done, total| drop(window.emit("download", json!({"done": done, "total": total})));
    net::download(&app.http, &update.url, &target, progress).await?;
    // The connection stays until the installer really runs: the user may refuse its prompt.
    system::install(&target).await?;
    app.session.stop().await;
    window.exit(0);
    Ok(())
}

/// A line of the page for the program's log; only a run with WE1SSCONNECT_TRACE sends any.
#[tauri::command]
pub fn trace(text: &str) {
    eprintln!("window: {text}");
}

#[tauri::command]
pub fn open_url(url: &str) -> Result<()> {
    system::open_external(url)
}

#[tauri::command]
pub async fn xray_version(app: Shared<'_>) -> Result<String> {
    app.session.system().tools().await?.version().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_core::model::Profile;

    fn state() -> Saved {
        let server = |id: &str, ping| Server {
            id: id.into(),
            name: id.into(),
            outbound: json!({"protocol": "vless", "settings": {"address": "h.example", "port": 443}}),
            ping: Some(ping),
        };
        let mut state = Saved::default();
        state.upsert(Profile {
            id: "home".into(),
            servers: vec![server("a", 50)],
            ..Profile::default()
        });
        let corp = vec![server("x", 10), server("y", 70)];
        state.upsert(Profile {
            id: "corp".into(),
            restricted: true,
            servers: corp,
            ..Profile::default()
        });
        state
    }

    #[test]
    fn live_data_names_no_hidden_server() {
        let state = state();
        let row = |tag: &str| json!({"tag": tag, "alive": true, "delay": 5, "error": "dial h.example"});
        let report = json!([row("s-a"), row("s-x"), row("s-gone")]);
        assert_eq!(
            shown_observation(&state, &report),
            json!([{"tag": "s-a", "alive": true, "delay": 5}])
        );
        assert_eq!(shown_tag(&state, "s-a"), "s-a");
        let (x, y) = (shown_tag(&state, "s-x"), shown_tag(&state, "s-y"));
        assert!(x != y && x.starts_with("hidden-") && !x.contains("s-x"), "{x} {y}");
        assert_eq!(
            (shown_tag(&state, ""), shown_tag(&state, "direct")),
            (String::new(), String::new())
        );
    }

    #[test]
    fn a_connection_uses_every_server_and_pins_only_a_visible_one() {
        let mut state = state();
        let target = |state: &Saved| {
            let made = connection(state, true, "/geo".as_ref(), Inbounds::Proxy).unwrap();
            assert_eq!(made.config["outbounds"][2]["tag"], "s-y");
            (
                made.target,
                made.config["routing"]["balancers"][0]["fallbackTag"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            )
        };
        assert_eq!(target(&state), ("s-a".into(), "s-a".into()));
        state.selected_id = Some(AUTO_ID.into());
        assert_eq!(
            target(&state),
            (String::new(), "s-x".into()),
            "the fastest one serves first"
        );
        state.selected_id = Some("y".into());
        assert_eq!(
            target(&state),
            (String::new(), "s-x".into()),
            "a hidden server is never pinned"
        );
        assert!(connection(&Saved::default(), true, "/geo".as_ref(), Inbounds::Proxy).is_err());
    }
}
