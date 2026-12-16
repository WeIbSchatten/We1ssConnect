//! What the screens can ask for, the same on the phone and the computer. The screens only draw;
//! every decision is made here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::config::{
    Endpoint, PING_URL, build_ping_config, build_vpn_config, server_endpoint, server_id_from_tag, server_tag,
};
use crate::error::{AppError, Result};
use crate::geo::{self, Readiness, Sources};
use crate::model::{AUTO_ID, BalancerStrategy, PingMode, Server, Settings};
use crate::portal::{self, Credentials, HeldLogin, LoginStep};
use crate::state::{Selection, State, Store};
use crate::subscription::{self, ShareLinks};
use crate::tunnel::{ConnectionState, Status};
use crate::updater::{self, Update};
use crate::{net, now_ms};

/// Who tells the exit address; each goes through the tunnel.
const IP_SERVICES: [&str; 2] = ["https://api.ip.sb/geoip", "https://ipwho.is/"];
/// libXray measures at most five configs per call.
const PING_BATCH: usize = 5;
const PING_SECONDS: u64 = 5;

/// What Xray does without a tunnel.
pub trait Tools: ShareLinks + Send {
    fn share_link(&self, outbound: Value) -> impl Future<Output = Result<String>> + Send;
    /// Delays through each config's "proxy" outbound with nothing running; -1 marks no answer.
    fn ping(&self, configs: &[Value], url: &str, seconds: u64) -> impl Future<Output = Result<Vec<i64>>> + Send;
    fn version(&self) -> impl Future<Output = Result<String>> + Send;
}

/// A connection for the platform to make.
pub struct Start {
    /// The shared config; the platform adds its own inbounds and file locations.
    pub config: Value,
    pub choice: Choice,
    pub settings: Settings,
}

/// What the user chose to connect through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The pinned outbound, or "" for the balancer's choice.
    pub target: String,
    /// The pinned server's name; none while the balancer picks.
    pub server: Option<String>,
    pub balancer: BalancerStrategy,
    pub language: String,
}

impl Choice {
    fn of(state: &State) -> Self {
        let (target, server) = match state.selection() {
            Selection::Pinned(server) => (server_tag(&server.id), Some(server.name.clone())),
            Selection::Auto => (String::new(), None),
        };
        Self {
            target,
            server,
            balancer: state.settings.balancer,
            language: state.settings.language.clone(),
        }
    }
}

/// What differs between a phone and a computer.
pub trait Platform: Send + Sync + 'static {
    type Tools: Tools;
    /// The end of this build's file name in a release, such as `android-arm64-v8a.apk`.
    fn asset(&self) -> String;
    fn device_name(&self) -> String;
    /// Tells the screens about something: an event's name and its data.
    fn emit(&self, event: &str, data: Value);
    fn tools(&self) -> impl Future<Output = Result<Self::Tools>> + Send;
    fn status(&self) -> Status;
    /// Asks the user for what a connection needs from the system.
    fn allow(&self) -> impl Future<Output = Result<()>> + Send;
    /// Takes a turn for a connection that still has to be prepared; a later turn or a stop makes
    /// it void.
    fn reserve(&self) -> u64;
    /// Connects in the background; the outcome arrives as a status.
    fn start(&self, turn: u64, start: Start) -> impl Future<Output = Result<()>> + Send;
    fn stop(&self) -> impl Future<Output = Result<()>> + Send;
    /// Pins a server of the running tunnel, named if the user picked it. False means that only a
    /// reconnect helps.
    fn set_target(&self, choice: &Choice) -> impl Future<Output = Result<bool>> + Send;
    /// Something the last connection used is gone, so nothing may bring that connection back.
    fn forget_connection(&self) -> impl Future<Output = Result<()>> + Send;
    fn set_kill_switch(&self, on: bool) -> impl Future<Output = Result<()>> + Send;
    fn traffic(&self) -> impl Future<Output = Result<Value>> + Send;
    fn observation(&self) -> impl Future<Output = Result<Value>> + Send;
    fn balancer_target(&self) -> impl Future<Output = Result<String>> + Send;
    /// A GET through the tunnel.
    fn fetch(&self, client: &Client, url: &str) -> impl Future<Output = Result<String>> + Send;
    /// Delays to the servers' own addresses, outside the tunnel; -1 marks no answer.
    fn server_pings(&self, targets: Vec<Option<Endpoint>>) -> impl Future<Output = Vec<i64>> + Send;
    /// An empty folder for a downloaded update.
    fn update_dir(&self) -> Result<PathBuf>;
    fn install(&self, file: &Path) -> impl Future<Output = Result<()>> + Send;
}

pub struct App<P> {
    pub store: Arc<Store>,
    pub platform: P,
    http: Client,
    geo_dir: PathBuf,
    /// Two downloads at once would write over each other.
    geo_update: tokio::sync::Mutex<()>,
    sources: Sources,
    version: String,
    /// The release the last check found: the only one that can be installed.
    update: Mutex<Option<Update>>,
}

fn field<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args[name].clone()).map_err(|_| AppError::other(format!("bad argument {name}")))
}

impl<P: Platform> App<P> {
    pub fn new(platform: P, store: Arc<Store>, geo_dir: PathBuf, version: &str) -> Result<Self> {
        Self::with_sources(platform, store, geo_dir, version, Sources::default())
    }

    /// With the rule files from somewhere else, for tests.
    pub fn with_sources(
        platform: P,
        store: Arc<Store>,
        geo_dir: PathBuf,
        version: &str,
        sources: Sources,
    ) -> Result<Self> {
        Ok(Self {
            store,
            platform,
            http: net::client(version)?,
            geo_dir,
            geo_update: tokio::sync::Mutex::new(()),
            sources,
            version: version.into(),
            update: Mutex::new(None),
        })
    }

    /// Everything the screens draw from.
    pub fn snapshot(&self) -> Value {
        json!({
            "state": self.store.get().view(),
            "status": self.platform.status(),
            "geoUpdatedAt": geo::updated_at(&self.geo_dir),
            "platform": self.platform.asset(),
            "version": self.version,
        })
    }

    /// Answers a command of the screens.
    pub async fn call(self: &Arc<Self>, command: &str, args: Value) -> Result<Value> {
        let done = |result: Result<()>| result.map(|()| Value::Null);
        match command {
            "snapshot" => Ok(self.snapshot()),
            "select_server" => done(self.select_server(&field::<String>(&args, "id")?)),
            "update_settings" => done(self.update_settings(field(&args, "patch")?)),
            "remove_server" => {
                let id: String = field(&args, "id")?;
                self.store.update(|s| s.remove_server(&id))?;
                done(self.platform.forget_connection().await)
            }
            "remove_profile" => {
                let id: String = field(&args, "id")?;
                portal::remove_profile(&self.store, &self.http, &id).await?;
                done(self.platform.forget_connection().await)
            }
            "add_from_text" => {
                let (text, name): (String, Option<String>) = (field(&args, "text")?, field(&args, "name")?);
                let group: String = field(&args, "groupName")?;
                let tools = self.platform.tools().await?;
                let added =
                    subscription::add_from_text(&self.store, &self.http, &tools, &text, name.as_deref(), &group)
                        .await?;
                Ok(added.into())
            }
            "login" => self.login(&args).await,
            "verify_login" => {
                let (held, code): (HeldLogin, String) = (field(&args, "held")?, field(&args, "code")?);
                let tools = self.platform.tools().await?;
                let profile = portal::verify(&self.store, &self.http, &tools, &held, &code).await?;
                Ok(profile.id.into())
            }
            "resend_login_code" => done(portal::resend(&self.http, &field(&args, "held")?).await),
            "refresh_profile" => {
                let id: String = field(&args, "id")?;
                let tools = self.platform.tools().await?;
                done(subscription::refresh(&self.store, &self.http, &tools, &id).await)
            }
            "refresh_all" => {
                let tools = self.platform.tools().await?;
                let failed = subscription::refresh_all(&self.store, &self.http, &tools).await;
                Ok(json!(failed))
            }
            "refresh_stale" => done(self.refresh_stale().await),
            "share_link" => self.share_link(&field::<String>(&args, "id")?).await.map(Into::into),
            "connect" => self.connect().await.map(Into::into),
            "disconnect" => done(self.platform.stop().await),
            "apply_selection" => done(self.apply_selection().await),
            "set_kill_switch" => {
                let on: bool = field(&args, "on")?;
                self.store.update(|s| s.settings.kill_switch = on)?;
                done(self.platform.set_kill_switch(on).await)
            }
            "traffic" => self.platform.traffic().await,
            "observation" => {
                let report = self.platform.observation().await?;
                Ok(shown_observation(&self.store.get(), &report))
            }
            "balancer_target" => {
                let tag = self.platform.balancer_target().await?;
                Ok(shown_tag(&self.store.get(), &tag).into())
            }
            "exit_ip" => self.exit_ip(field(&args, "service")?).await,
            "server_pings" => {
                let servers: Vec<Server> = self.store.get().visible_servers().cloned().collect();
                Ok(json!(self.direct_pings(&servers).await))
            }
            "ping_all" => done(self.ping_all().await),
            "geo_updated_at" => Ok(geo::updated_at(&self.geo_dir).into()),
            "update_geo" => self.update_geo(&self.store.get().settings).await.map(Into::into),
            "check_update" => self.check_update().await.map(|found| json!(found)),
            "install_update" => done(self.install_update().await),
            "xray_version" => self.platform.tools().await?.version().await.map(Into::into),
            _ => Err(AppError::other(format!("no command {command}"))),
        }
    }

    pub fn is_active(&self) -> bool {
        !matches!(
            self.platform.status().state,
            ConnectionState::Disconnected | ConnectionState::Error
        )
    }

    fn select_server(&self, id: &str) -> Result<()> {
        self.store.update(|s| {
            if id == AUTO_ID || s.visible_servers().any(|x| x.id == id) {
                s.selected_id = Some(id.into());
            }
        })
    }

    /// Settings the screens changed; one they got wrong changes nothing.
    fn update_settings(&self, patch: Map<String, Value>) -> Result<()> {
        let mut settings = json!(self.store.get().settings);
        for (key, value) in patch {
            settings[key] = value;
        }
        let settings: Settings = serde_json::from_value(settings).map_err(AppError::other)?;
        self.store.update(|s| s.settings = settings)
    }

    /// The id of the saved profile, or a login that waits for a code. The password goes nowhere
    /// but to the server.
    async fn login(&self, args: &Value) -> Result<Value> {
        let text = |name| field::<String>(args, name);
        let (address, login, password) = (text("address")?, text("login")?, text("password")?);
        let credentials = Credentials {
            address: &address,
            login: &login,
            password: &password,
            language: &text("language")?,
        };
        let tools = self.platform.tools().await?;
        let device = self.platform.device_name();
        Ok(
            match portal::login(&self.store, &self.http, &tools, credentials, &device).await? {
                LoginStep::Done(profile) => json!({"id": profile.id}),
                LoginStep::Held(held) => json!({"held": held}),
            },
        )
    }

    async fn refresh_stale(&self) -> Result<()> {
        if self.store.get().profiles.iter().any(|p| p.url.is_some()) {
            let tools = self.platform.tools().await?;
            subscription::refresh_stale(&self.store, &self.http, &tools, now_ms()).await;
        }
        Ok(())
    }

    /// A server as a share link (vless://…). Hidden servers have none.
    async fn share_link(&self, id: &str) -> Result<String> {
        let state = self.store.get();
        let server = state
            .visible_servers()
            .find(|s| s.id == id)
            .ok_or_else(|| AppError::other("no such server"))?;
        let mut outbound = server.outbound.clone();
        outbound["tag"] = server.name.clone().into();
        self.platform.tools().await?.share_link(outbound).await
    }

    async fn update_geo(&self, settings: &Settings) -> Result<i64> {
        let before = geo::updated_at(&self.geo_dir);
        let _alone = self.geo_update.lock().await;
        let now = geo::updated_at(&self.geo_dir);
        let ready = geo::readiness(&self.store, &self.geo_dir, &self.sources, settings, now_ms());
        if now != before && ready == Readiness::Ready {
            // Another download brought what this one was asked for while it waited.
            return Ok(now);
        }
        geo::update(&self.store, &self.http, &self.geo_dir, &self.sources, settings).await
    }

    /// Whether the rule files are there; old ones serve now and are refreshed in the background.
    async fn ensure_geo(self: &Arc<Self>, settings: &Settings) -> bool {
        match geo::readiness(&self.store, &self.geo_dir, &self.sources, settings, now_ms()) {
            Readiness::Ready => true,
            Readiness::Missing => self.update_geo(settings).await.is_ok(),
            Readiness::Stale => {
                let (app, settings) = (self.clone(), settings.clone());
                tokio::spawn(async move { app.update_geo(&settings).await });
                true
            }
        }
    }

    /// Connects in the background; the outcome arrives as a status. False means the tunnel goes
    /// up without the rules that need geo files.
    pub async fn connect(self: &Arc<Self>) -> Result<bool> {
        let turn = self.platform.reserve();
        if self.store.get().servers().is_empty() {
            return Err(AppError::new("no_servers_yet", "no servers"));
        }
        self.platform.allow().await?;
        let geo = self.ensure_geo(&self.store.get().settings).await;
        // The rule files can take a while; what the user changed meanwhile counts.
        self.platform.start(turn, connection(&self.store.get(), geo)?).await?;
        Ok(geo)
    }

    /// Applies the chosen server to the running tunnel without reconnecting, unless the kill
    /// switch holds a tunnel that has no servers.
    async fn apply_selection(self: &Arc<Self>) -> Result<()> {
        if !self.is_active() {
            return Ok(());
        }
        if !self.platform.set_target(&Choice::of(&self.store.get())).await? {
            self.connect().await?;
        }
        Ok(())
    }

    /// What an address service says about the tunnel's exit; `service` is its number in the list.
    async fn exit_ip(&self, service: usize) -> Result<Value> {
        let url = IP_SERVICES
            .get(service)
            .ok_or_else(|| AppError::other("no such service"))?;
        let body = self.platform.fetch(&self.http, url).await?;
        serde_json::from_str(&body).map_err(AppError::other)
    }

    async fn direct_pings(&self, servers: &[Server]) -> BTreeMap<String, i64> {
        let targets = servers.iter().map(|s| server_endpoint(&s.outbound)).collect();
        let delays = self.platform.server_pings(targets).await;
        let delays = delays.into_iter().chain(std::iter::repeat(-1));
        servers.iter().map(|s| s.id.clone()).zip(delays).collect()
    }

    /// Measures every server and saves the delays: to the server itself, or through it.
    async fn ping_all(&self) -> Result<()> {
        let state = self.store.get();
        let servers = state.servers();
        if state.settings.ping_mode == PingMode::Server {
            let pings = self.direct_pings(&servers).await;
            return self.store.update(|s| s.set_pings(&pings));
        }
        if self.is_active() {
            return Err(AppError::new("ping_stop_first", "disconnect first"));
        }
        let tools = self.platform.tools().await?;
        for batch in servers.chunks(PING_BATCH) {
            let configs: Vec<Value> = batch
                .iter()
                .map(|s| build_ping_config(&s.outbound, &state.settings))
                .collect();
            let delays = tools.ping(&configs, PING_URL, PING_SECONDS).await?;
            let delays = delays.into_iter().chain(std::iter::repeat(-1));
            let pings = batch.iter().map(|s| s.id.clone()).zip(delays).collect();
            self.store.update(|s| s.set_pings(&pings))?;
        }
        Ok(())
    }

    async fn check_update(&self) -> Result<Option<Update>> {
        let found = updater::check(&self.http, updater::LATEST, &self.version, &self.platform.asset()).await?;
        *self.update.lock().unwrap_or_else(PoisonError::into_inner) = found.clone();
        Ok(found)
    }

    /// Downloads the release the last check found and hands it to the system's installer.
    async fn install_update(&self) -> Result<()> {
        let found = self.update.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let update = found.ok_or_else(|| AppError::other("no update was found"))?;
        let version = update.version.replace(['/', '\\'], "_");
        let name = format!("we1ssconnect-{version}-{}", self.platform.asset());
        let target = self.platform.update_dir()?.join(name);
        let progress = |done, total| self.platform.emit("download", json!({"done": done, "total": total}));
        net::download(&self.http, &update.url, &target, progress).await?;
        self.platform.install(&target).await
    }
}

fn connection(state: &State, geo: bool) -> Result<Start> {
    let fallback = match state.selection() {
        Selection::Pinned(server) => Some(server),
        Selection::Auto => state.fastest(),
    };
    let fallback = fallback.ok_or_else(|| AppError::new("no_servers_yet", "no servers"))?;
    Ok(Start {
        config: build_vpn_config(&state.servers(), fallback, &state.settings, geo),
        choice: Choice::of(state),
        settings: state.settings.clone(),
    })
}

/// An outbound tag as the screens may see it: a hidden server is only a number, which is enough
/// to notice that the balancer moved.
fn shown_tag(state: &State, tag: &str) -> String {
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
fn shown_observation(state: &State, report: &Value) -> Value {
    let tags: Vec<String> = state.visible_servers().map(|s| server_tag(&s.id)).collect();
    let rows = report
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| tags.iter().any(|t| row["tag"] == t.as_str()));
    rows.map(|row| json!({"tag": row["tag"], "alive": row["alive"], "delay": row["delay"]}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Profile;

    fn state() -> State {
        let server = |id: &str, ping| Server {
            id: id.into(),
            name: id.into(),
            outbound: json!({"protocol": "vless", "settings": {"address": "h.example", "port": 443}}),
            ping: Some(ping),
        };
        let mut state = State::default();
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
        let target = |state: &State| {
            let made = connection(state, true).unwrap();
            assert_eq!(made.config["outbounds"][2]["tag"], "s-y");
            let fallback = made.config["routing"]["balancers"][0]["fallbackTag"].clone();
            (
                made.choice.target,
                made.choice.server,
                fallback.as_str().unwrap().to_string(),
            )
        };
        assert_eq!(target(&state), ("s-a".into(), Some("a".into()), "s-a".into()));
        state.selected_id = Some(AUTO_ID.into());
        assert_eq!(
            target(&state),
            (String::new(), None, "s-x".into()),
            "the fastest one serves first"
        );
        state.selected_id = Some("y".into());
        assert_eq!(
            target(&state),
            (String::new(), None, "s-x".into()),
            "a hidden server is never pinned or named"
        );
        assert!(connection(&State::default(), true).is_err());
    }
}
