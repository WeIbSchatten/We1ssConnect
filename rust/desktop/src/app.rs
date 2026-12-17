//! The app on a computer: the shared commands on top of an Xray process of its own.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use app_core::app::{Choice, Platform, Start};
use app_core::config::Endpoint;
use app_core::error::{AppError, Result};
use app_core::model::DesktopMode;
use app_core::net;
use app_core::tunnel::Status;
use engine::client::Helper;
use engine::desktop_config::{Inbounds, Os, desktop_config};
use engine::elevate;
use engine::ping::measure;
use engine::session::{Connect, Engine, Session};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, State};

use crate::computer::{Computer, this_os};
use crate::system;

const PING_LIMIT: Duration = Duration::from_secs(3);
const FETCH_MS: u64 = 8000;

pub type App = app_core::app::App<Desktop>;

pub struct Desktop {
    pub session: Session<Computer>,
    pub geo_dir: PathBuf,
    pub handle: AppHandle,
    /// The tray icon is there, so the window can hide.
    pub in_tray: AtomicBool,
}

impl Desktop {
    async fn running(&self) -> Result<(Helper, DesktopMode)> {
        self.session
            .current()
            .await
            .ok_or_else(|| AppError::other("not connected"))
    }
}

impl Platform for Desktop {
    type Tools = Helper;

    fn asset(&self) -> String {
        system::ASSET.into()
    }

    fn device_name(&self) -> String {
        system::device_name()
    }

    fn emit(&self, event: &str, data: Value) {
        let _ = self.handle.emit(event, data);
    }

    async fn tools(&self) -> Result<Helper> {
        self.session.system().tools().await
    }

    fn status(&self) -> Status {
        self.session.status()
    }

    /// The administrator prompt of VPN mode comes with the helper itself.
    async fn allow(&self) -> Result<()> {
        Ok(())
    }

    fn reserve(&self) -> u64 {
        self.session.reserve()
    }

    async fn start(&self, turn: u64, start: Start) -> Result<()> {
        let inbounds = match start.settings.desktop_mode {
            DesktopMode::Proxy => Inbounds::Proxy,
            DesktopMode::Vpn => Inbounds::Tun {
                os: this_os().await,
                ipv6: start.settings.ipv6,
            },
        };
        if matches!(
            inbounds,
            Inbounds::Tun {
                os: Os::Linux { resolved: false },
                ..
            }
        ) {
            self.emit("warning", "dnsMayLeak".into());
        }
        let request = Connect {
            config: desktop_config(start.config, &self.geo_dir, inbounds),
            target: start.choice.target,
            mode: start.settings.desktop_mode,
            kill_switch: start.settings.kill_switch,
        };
        let session = self.session.clone();
        tauri::async_runtime::spawn(async move { session.start_as(turn, request).await });
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        self.session.stop().await;
        Ok(())
    }

    async fn set_target(&self, choice: &Choice) -> Result<bool> {
        self.session.set_target(&choice.target).await
    }

    /// Only the app itself connects here.
    async fn forget_connection(&self) -> Result<()> {
        Ok(())
    }

    async fn set_kill_switch(&self, on: bool) -> Result<()> {
        self.session.set_kill_switch(on).await;
        Ok(())
    }

    async fn traffic(&self) -> Result<Value> {
        self.running().await?.0.traffic().await
    }

    async fn observation(&self) -> Result<Value> {
        self.running().await?.0.observation().await
    }

    async fn balancer_target(&self) -> Result<String> {
        self.running().await?.0.balancer_target().await
    }

    async fn fetch(&self, client: &Client, url: &str) -> Result<String> {
        let (helper, mode) = self.running().await?;
        match mode {
            DesktopMode::Proxy => helper.http_get(url, FETCH_MS).await,
            // The system's routes lead into the TUN.
            DesktopMode::Vpn => {
                let answer = net::request(client, Method::GET, url, net::Request::default()).await?;
                Ok(answer.body)
            }
        }
    }

    async fn server_pings(&self, targets: Vec<Option<Endpoint>>) -> Vec<i64> {
        measure(targets, PING_LIMIT).await
    }

    fn update_dir(&self) -> Result<PathBuf> {
        Ok(std::env::temp_dir())
    }

    /// Starts the update; the app quits so it can be replaced.
    async fn install(&self, file: &Path) -> Result<()> {
        // The connection stays until the installer really runs: the user may refuse its prompt.
        system::install(file).await?;
        self.session.stop().await;
        #[cfg(unix)]
        system::start_after_us()?;
        self.handle.exit(0);
        Ok(())
    }
}

/// The window's way to the commands of `app_core::app`.
#[tauri::command]
pub async fn call(app: State<'_, Arc<App>>, command: String, args: Value) -> Result<Value> {
    app.call(&command, args).await
}

#[tauri::command]
pub fn vpn_mode_available() -> Value {
    let reason = elevate::unavailable();
    json!({"ok": reason.is_none(), "reason": reason.unwrap_or_default()})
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
