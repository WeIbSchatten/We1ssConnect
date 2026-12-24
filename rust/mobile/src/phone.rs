//! The app on a phone. The VPN itself is Kotlin on Android and Swift on iOS, because the system
//! starts it without the app; this side decides what it runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::app::{Choice, Platform, Start, Tools};
use app_core::config::Endpoint;
use app_core::error::{AppError, Result};
use app_core::model::BalancerStrategy;
use app_core::subscription::ShareLinks;
use app_core::tunnel::{ConnectionState, Status};
use reqwest::Client;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const PING_MS: u64 = 3000;
const FETCH_MS: u64 = 8000;

/// The part in the system's own language. `ask` blocks, some questions for as long as the user thinks.
pub trait Native: Send + Sync + 'static {
    /// The answer is `{"ok": value}` or `{"error": {"code", "message"}}`.
    fn ask(&self, question: &str, args: &str) -> Result<String>;
    fn event(&self, name: &str, data: &str);
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Ok(Value),
    Error { code: String, message: String },
}

fn read<T: DeserializeOwned>(raw: &str) -> Result<T> {
    match serde_json::from_str(raw).map_err(AppError::other)? {
        Answer::Ok(value) => serde_json::from_value(value).map_err(AppError::other),
        Answer::Error { code, message } => Err(AppError::new(&code, message)),
    }
}

/// Questions to the native side from async code.
#[derive(Clone)]
pub struct Asker(pub Arc<dyn Native>);

impl Asker {
    async fn ask<T: DeserializeOwned>(&self, question: &'static str, args: Value) -> Result<T> {
        let native = self.0.clone();
        let asked = tokio::task::spawn_blocking(move || native.ask(question, &args.to_string()));
        read(&asked.await.map_err(AppError::other)??)
    }
}

impl ShareLinks for Asker {
    async fn convert(&self, text: &str) -> Result<Value> {
        self.ask("convert", json!({"text": text})).await
    }
}

impl Tools for Asker {
    async fn share_link(&self, outbound: Value) -> Result<String> {
        let config = json!({"outbounds": [outbound]}).to_string();
        let links: String = self.ask("share_links", json!({"config": config})).await?;
        let link = links.lines().map(str::trim).find(|l| !l.is_empty());
        link.map(Into::into).ok_or_else(|| AppError::other("no link"))
    }

    async fn ping(&self, configs: &[Value], url: &str, seconds: u64) -> Result<Vec<i64>> {
        let configs: Vec<String> = configs.iter().map(Value::to_string).collect();
        self.ask("ping", json!({"configs": configs, "url": url, "seconds": seconds}))
            .await
    }

    async fn version(&self) -> Result<String> {
        self.ask("xray_version", Value::Null).await
    }
}

/// What the native side knows about this phone.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub name: String,
    /// The preferred ABI, such as arm64-v8a.
    pub abi: String,
    /// The folder the system installer may read updates from.
    pub updates: PathBuf,
    /// The language the user reads first, such as ru-RU.
    #[serde(default)]
    pub language: Option<String>,
}

pub struct Phone {
    native: Asker,
    device: Device,
    /// The newest connect or disconnect the user asked for.
    requests: AtomicU64,
}

impl Phone {
    pub fn new(native: Arc<dyn Native>, device: Device) -> Self {
        Self {
            native: Asker(native),
            device,
            requests: AtomicU64::new(0),
        }
    }
}

/// The notification's title: the pinned server, or how one is picked.
fn title(choice: &Choice) -> String {
    let russian = choice.language != "en";
    let round_robin = choice.balancer == BalancerStrategy::RoundRobin;
    let automatic = match (russian, round_robin) {
        (true, false) => "Авто (самый быстрый)",
        (true, true) => "Авто (по кругу)",
        (false, false) => "Auto (fastest)",
        (false, true) => "Auto (round robin)",
    };
    choice.server.clone().unwrap_or_else(|| automatic.into())
}

impl Platform for Phone {
    type Tools = Asker;

    fn asset(&self) -> String {
        format!("{}.apk", self.device.abi)
    }

    fn device_name(&self) -> String {
        self.device.name.clone()
    }

    fn emit(&self, event: &str, data: Value) {
        self.native.0.event(event, &data.to_string());
    }

    async fn tools(&self) -> Result<Asker> {
        Ok(self.native.clone())
    }

    /// The service's own word: it may run since before the app was opened.
    fn status(&self) -> Status {
        let status = self.native.0.ask("status", "null").and_then(|raw| read(&raw));
        status.unwrap_or_else(|err| Status {
            state: ConnectionState::Error,
            error: Some(err.message),
        })
    }

    async fn allow(&self) -> Result<()> {
        if self.native.ask("allow_vpn", Value::Null).await? {
            Ok(())
        } else {
            Err(AppError::new("vpn_denied", "no permission for a VPN"))
        }
    }

    fn reserve(&self) -> u64 {
        self.requests.fetch_add(1, Ordering::SeqCst) + 1
    }

    async fn start(&self, turn: u64, start: Start) -> Result<()> {
        if self.requests.load(Ordering::SeqCst) != turn {
            return Ok(());
        }
        let settings = &start.settings;
        let request = json!({
            "title": title(&start.choice),
            "config": start.config.to_string(),
            "target": start.choice.target,
            "appMode": settings.app_mode,
            "apps": settings.apps,
            "killSwitch": settings.kill_switch,
        });
        self.native.ask("start", request).await
    }

    async fn stop(&self) -> Result<()> {
        self.reserve();
        self.native.ask("stop", Value::Null).await
    }

    async fn set_target(&self, choice: &Choice) -> Result<bool> {
        let args = json!({"target": choice.target, "title": title(choice)});
        self.native.ask("set_target", args).await
    }

    /// The tile and "Always-on VPN" connect without the app, with what the service remembers.
    async fn forget_connection(&self) -> Result<()> {
        self.native.ask("forget_connection", Value::Null).await
    }

    async fn set_kill_switch(&self, on: bool) -> Result<()> {
        self.native.ask("set_kill_switch", json!({"on": on})).await
    }

    async fn traffic(&self) -> Result<Value> {
        self.native.ask("traffic", Value::Null).await
    }

    async fn observation(&self) -> Result<Value> {
        self.native.ask("observation", Value::Null).await
    }

    async fn balancer_target(&self) -> Result<String> {
        self.native.ask("balancer_target", Value::Null).await
    }

    /// The app itself is outside the tunnel, so Xray makes the request.
    async fn fetch(&self, _client: &Client, url: &str) -> Result<String> {
        self.native.ask("fetch", json!({"url": url, "ms": FETCH_MS})).await
    }

    async fn server_pings(&self, targets: Vec<Option<Endpoint>>) -> Vec<i64> {
        let count = targets.len();
        let asked = self
            .native
            .ask("server_pings", json!({"targets": targets, "ms": PING_MS}));
        asked.await.unwrap_or_else(|_| vec![-1; count])
    }

    fn update_dir(&self) -> Result<PathBuf> {
        let dir = &self.device.updates;
        match std::fs::remove_dir_all(dir) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => std::fs::create_dir_all(dir)?,
        }
        Ok(dir.clone())
    }

    async fn install(&self, file: &Path) -> Result<()> {
        self.native.ask("install", json!({"file": file})).await
    }
}
