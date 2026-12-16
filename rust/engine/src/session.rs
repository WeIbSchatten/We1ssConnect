//! One connection: which engine runs Xray, the system proxy in proxy mode, and the kill switch
//! in VPN mode.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use app_core::config::PING_URL;
use app_core::error::{AppError, Result};
use app_core::model::DesktopMode;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{Mutex, MutexGuard, watch};

use crate::desktop_config::blackhole_config;

/// Failed checks in a row that mark the server as lost.
const PROBE_FAILURES: u32 = 3;
/// Missed health checks in a row that mark the Xray process as gone.
const HEALTH_FAILURES: u32 = 2;

/// The Xray process is gone; the window has a text for this code.
pub const CORE_STOPPED: &str = "core-stopped";

/// Something that runs one Xray instance.
pub trait Engine: Clone + Send + Sync + 'static {
    fn start(&self, config: &Value, target: &str) -> impl Future<Output = Result<()>> + Send;
    fn stop(&self) -> impl Future<Output = Result<()>> + Send;
    fn set_target(&self, target: &str) -> impl Future<Output = Result<()>> + Send;
    fn balancer_target(&self) -> impl Future<Output = Result<String>> + Send;
    fn delay(&self, url: &str, tag: &str, ms: u64) -> impl Future<Output = Result<i64>> + Send;
    fn running(&self) -> impl Future<Output = bool> + Send;
}

/// What a session needs from the computer.
pub trait System: Send + Sync + 'static {
    type Engine: Engine;
    /// The user's own Xray process, for proxy mode.
    fn local(&self) -> impl Future<Output = Result<Self::Engine>> + Send;
    /// An elevated one, for VPN mode; this shows the administrator prompt.
    fn elevated(&self) -> impl Future<Output = Result<Self::Engine>> + Send;
    fn set_proxy(&self, on: bool) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    /// The kill switch holds the tunnel while the server cannot be reached.
    Blocked,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Status {
    pub state: ConnectionState,
    pub error: Option<String>,
}

pub struct Connect {
    /// A config for this desktop, made for `mode`.
    pub config: Value,
    /// The pinned outbound, or "" for the balancer's choice.
    pub target: String,
    pub mode: DesktopMode,
    pub kill_switch: bool,
}

/// Turns tunnel checks into blocked / connected changes.
#[derive(Debug, Default)]
pub struct Probe {
    fails: u32,
    blocked: bool,
}

impl Probe {
    pub fn record(&mut self, ok: bool) -> Option<ConnectionState> {
        if ok {
            self.fails = 0;
            return std::mem::take(&mut self.blocked).then_some(ConnectionState::Connected);
        }
        self.fails += 1;
        if self.blocked || self.fails < PROBE_FAILURES {
            return None;
        }
        self.blocked = true;
        Some(ConnectionState::Blocked)
    }
}

struct Running<E> {
    engine: Option<E>,
    mode: Option<DesktopMode>,
    kill_switch: bool,
    /// The pinned outbound, or "" while the balancer picks.
    target: String,
    last_error: Option<String>,
    /// Changes on every start and stop, so late helpers and old checks are dropped.
    generation: u64,
}

struct Inner<S: System> {
    system: S,
    check_every: Duration,
    running: Mutex<Running<S::Engine>>,
    status: watch::Sender<Status>,
}

pub struct Session<S: System>(Arc<Inner<S>>);

impl<S: System> Clone for Session<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

type Guard<'a, S> = MutexGuard<'a, Running<<S as System>::Engine>>;

impl<S: System> Session<S> {
    pub fn new(system: S, check_every: Duration) -> Self {
        let running = Running {
            engine: None,
            mode: None,
            kill_switch: false,
            target: String::new(),
            last_error: None,
            generation: 0,
        };
        let status = watch::channel(Status::default()).0;
        Self(Arc::new(Inner {
            system,
            check_every,
            running: Mutex::new(running),
            status,
        }))
    }

    pub fn system(&self) -> &S {
        &self.0.system
    }

    pub fn status(&self) -> Status {
        self.0.status.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Status> {
        self.0.status.subscribe()
    }

    /// Shows a problem found before any connection.
    pub fn report(&self, error: &str) {
        self.set_status(ConnectionState::Error, Some(error.into()));
    }

    /// The engine of the current connection and its mode.
    pub async fn current(&self) -> Option<(S::Engine, DesktopMode)> {
        let running = self.0.running.lock().await;
        Some((running.engine.clone()?, running.mode?))
    }

    fn set_status(&self, state: ConnectionState, error: Option<String>) {
        self.0.status.send_replace(Status { state, error });
    }

    /// Connects, or applies a new config to the running connection. The outcome is the status.
    pub async fn start(&self, request: Connect) {
        let vpn = request.mode == DesktopMode::Vpn;
        let mut running = self.0.running.lock().await;
        running.generation += 1;
        let generation = running.generation;
        running.last_error = None;
        self.set_status(ConnectionState::Connecting, None);
        let reuse = if vpn && running.mode == Some(DesktopMode::Vpn) {
            running.engine.clone()
        } else {
            None
        };
        if reuse.is_none() {
            self.take_down(&mut running).await;
        }
        running.mode = Some(request.mode);
        running.target = request.target.clone();
        running.kill_switch = request.kill_switch && vpn;

        let launched = match reuse {
            Some(engine) => Ok(engine),
            None => {
                // The administrator prompt can take a minute; stop and status must not wait for it.
                drop(running);
                let system = &self.0.system;
                let launched = if vpn {
                    system.elevated().await
                } else {
                    system.local().await
                };
                running = self.0.running.lock().await;
                if running.generation != generation {
                    if let (Ok(engine), true) = (&launched, vpn) {
                        let _ = engine.stop().await;
                    }
                    return;
                }
                launched
            }
        };
        let engine = match launched {
            Ok(engine) => engine,
            Err(err) => {
                running.last_error = Some(err.message.clone());
                self.set_status(ConnectionState::Error, Some(err.message));
                return;
            }
        };
        running.engine = Some(engine.clone());
        if let Err(err) = engine.start(&request.config, &request.target).await {
            if !running.kill_switch {
                self.fail(&mut running, err.message).await;
                return;
            }
            // Keep the TUN and its routes with every packet dropped: nothing goes direct.
            if let Err(second) = engine.start(&blackhole_config(&request.config), "").await {
                self.fail(&mut running, format!("{}; {}", err.message, second.message))
                    .await;
                return;
            }
            running.last_error = Some(err.message.clone());
            self.set_status(ConnectionState::Blocked, Some(err.message));
            self.watch(generation);
            return;
        }
        if !vpn && let Err(err) = self.0.system.set_proxy(true).await {
            self.fail(&mut running, format!("system proxy: {}", err.message)).await;
            return;
        }
        self.set_status(ConnectionState::Connected, None);
        self.watch(generation);
    }

    pub async fn stop(&self) {
        let mut running = self.0.running.lock().await;
        running.generation += 1;
        self.take_down(&mut running).await;
        running.mode = None;
        self.set_status(ConnectionState::Disconnected, None);
    }

    /// Turning it off while blocked takes the tunnel down.
    pub async fn set_kill_switch(&self, on: bool) {
        let mut running = self.0.running.lock().await;
        running.kill_switch = on && running.mode == Some(DesktopMode::Vpn);
        if running.kill_switch || self.status().state != ConnectionState::Blocked {
            return;
        }
        let error = running.last_error.clone().unwrap_or_default();
        self.fail(&mut running, error).await;
    }

    /// Pins a server of the running tunnel without a reconnect; "" goes back to automatic.
    pub async fn set_target(&self, target: &str) -> Result<()> {
        let mut running = self.0.running.lock().await;
        let engine = running
            .engine
            .as_ref()
            .ok_or_else(|| AppError::other("not connected"))?;
        engine.set_target(target).await?;
        running.target = target.into();
        Ok(())
    }

    async fn fail(&self, running: &mut Guard<'_, S>, error: String) {
        running.generation += 1;
        self.take_down(running).await;
        running.last_error = Some(error.clone());
        self.set_status(ConnectionState::Error, Some(error));
    }

    /// Stops the engine and gives the system proxy back, in this order of what must not fail.
    async fn take_down(&self, running: &mut Guard<'_, S>) {
        if running.mode == Some(DesktopMode::Proxy) {
            let _ = self.0.system.set_proxy(false).await;
        }
        if let Some(engine) = running.engine.take() {
            let _ = engine.stop().await;
        }
    }

    /// Checks one connection until it is replaced or stopped: that the Xray process lives and,
    /// with the kill switch on, that traffic gets through.
    fn watch(&self, generation: u64) {
        let session = self.clone();
        tokio::spawn(async move {
            let mut missed = 0;
            let mut probe = Probe {
                blocked: session.status().state == ConnectionState::Blocked,
                ..Probe::default()
            };
            loop {
                tokio::time::sleep(session.0.check_every).await;
                let running = session.0.running.lock().await;
                let (true, Some(engine)) = (running.generation == generation, running.engine.clone()) else {
                    return;
                };
                let (kill_switch, mut tag) = (running.kill_switch, running.target.clone());
                drop(running);

                if engine.running().await {
                    missed = 0;
                } else {
                    missed += 1;
                    if missed >= HEALTH_FAILURES {
                        let mut running = session.0.running.lock().await;
                        if running.generation == generation {
                            session.fail(&mut running, CORE_STOPPED.into()).await;
                        }
                        return;
                    }
                    continue;
                }
                if !kill_switch {
                    probe = Probe::default();
                    continue;
                }
                if tag.is_empty() {
                    tag = engine.balancer_target().await.unwrap_or_default();
                }
                let reached = engine.delay(PING_URL, &tag, 5000).await.is_ok();
                let Some(state) = probe.record(reached) else { continue };
                let mut running = session.0.running.lock().await;
                if running.generation != generation || !running.kill_switch {
                    continue;
                }
                running.last_error = (state == ConnectionState::Blocked).then(|| "server unreachable".into());
                session.set_status(state, running.last_error.clone());
            }
        });
    }
}
