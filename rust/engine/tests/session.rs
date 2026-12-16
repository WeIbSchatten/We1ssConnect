use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::error::{AppError, Result};
use app_core::model::DesktopMode::{self, Proxy, Vpn};
use engine::desktop_config::{Inbounds, Os, desktop_config};
use engine::session::ConnectionState::{self, Blocked, Connected, Disconnected, Error};
use engine::session::{CORE_STOPPED, Connect, Engine, Probe, Session, System};
use serde_json::{Value, json};
use tokio::sync::Notify;

#[derive(Default, Clone)]
struct Log {
    configs: Vec<Value>,
    stops: usize,
    target: String,
    /// Consumed one per start; an empty queue starts fine.
    start_errors: VecDeque<&'static str>,
    unreachable: bool,
    /// Tags the delay checks went through.
    checked: Vec<String>,
    dead: bool,
    proxy: Vec<bool>,
    proxy_error: bool,
    launches: Vec<&'static str>,
    helpers_ended: usize,
    launch_error: Option<&'static str>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Log>>);

impl Fake {
    fn log(&self) -> std::sync::MutexGuard<'_, Log> {
        self.0.lock().unwrap()
    }

    /// A copy to assert on: two guards in one statement would deadlock.
    fn seen(&self) -> Log {
        self.log().clone()
    }
}

impl Engine for Fake {
    async fn start(&self, config: &Value, target: &str) -> Result<()> {
        let mut log = self.log();
        log.configs.push(config.clone());
        log.target = target.into();
        log.start_errors.pop_front().map_or(Ok(()), |e| Err(AppError::other(e)))
    }
    async fn stop(&self) -> Result<()> {
        self.log().stops += 1;
        Ok(())
    }
    async fn set_target(&self, target: &str) -> Result<()> {
        self.log().target = target.into();
        Ok(())
    }
    async fn balancer_target(&self) -> Result<String> {
        Ok("s-fastest".into())
    }
    async fn delay(&self, _: &str, tag: &str, _: u64) -> Result<i64> {
        self.log().checked.push(tag.into());
        if self.log().unreachable {
            Err(AppError::other("timeout"))
        } else {
            Ok(1)
        }
    }
    async fn running(&self) -> bool {
        !self.log().dead
    }
}

struct Computer {
    engine: Fake,
    /// Holds the administrator prompt open until notified.
    prompt: Option<(Arc<Notify>, Arc<Notify>)>,
}

impl System for Computer {
    type Engine = Fake;
    async fn local(&self) -> Result<Fake> {
        self.launch("local")
    }
    async fn elevated(&self) -> Result<Fake> {
        if let Some((shown, answered)) = &self.prompt {
            shown.notify_one();
            answered.notified().await;
        }
        self.launch("elevated")
    }
    fn helper_ended(&self) {
        self.engine.log().helpers_ended += 1;
    }
    async fn set_proxy(&self, on: bool) -> Result<()> {
        let mut log = self.engine.log();
        log.proxy.push(on);
        if on && log.proxy_error {
            Err(AppError::other("registry"))
        } else {
            Ok(())
        }
    }
}

impl Computer {
    fn launch(&self, kind: &'static str) -> Result<Fake> {
        let mut log = self.engine.log();
        log.launches.push(kind);
        match log.launch_error {
            Some(code) => Err(AppError::new(code, code)),
            None => Ok(self.engine.clone()),
        }
    }
}

const TICK: Duration = Duration::from_secs(5);

fn session() -> (Session<Computer>, Fake) {
    let engine = Fake::default();
    (
        Session::new(
            Computer {
                engine: engine.clone(),
                prompt: None,
            },
            TICK,
        ),
        engine,
    )
}

fn connect(mode: DesktopMode, kill_switch: bool) -> Connect {
    let inbounds = if mode == Vpn {
        Inbounds::Tun {
            os: Os::Windows,
            ipv6: false,
        }
    } else {
        Inbounds::Proxy
    };
    let shared = json!({"outbounds": [{"tag": "s-a"}], "routing": {}});
    let config = desktop_config(shared, "/geo".as_ref(), inbounds);
    Connect {
        config,
        target: "s-a".into(),
        mode,
        kill_switch,
    }
}

#[track_caller]
fn assert_status(session: &Session<Computer>, state: ConnectionState, error: Option<&str>) {
    let status = session.status();
    assert_eq!((status.state, status.error.as_deref()), (state, error));
}

/// Lets `n` periodic checks run; the clock is paused, so this takes no real time.
async fn checks(n: u32) {
    tokio::time::sleep(TICK * n + TICK / 2).await;
}

#[tokio::test]
async fn proxy_mode_turns_the_system_proxy_on_after_the_start_and_off_before_the_stop() {
    let (s, f) = session();
    s.start(connect(Proxy, false)).await;
    assert_status(&s, Connected, None);
    assert_eq!(
        (f.seen().launches.clone(), f.seen().proxy.clone()),
        (vec!["local"], vec![true])
    );
    s.stop().await;
    assert_status(&s, Disconnected, None);
    assert_eq!((f.seen().proxy.clone(), f.seen().stops), (vec![true, false], 1));
    assert!(s.current().await.is_none());
}

#[tokio::test]
async fn a_failed_proxy_start_never_points_the_system_at_it() {
    let (s, f) = session();
    f.log().start_errors.push_back("bad config");
    s.start(connect(Proxy, true)).await;
    assert_status(&s, Error, Some("bad config"));
    assert_eq!(f.seen().configs.len(), 1, "proxy mode must not hold a blackhole");
    assert!(!f.seen().proxy.contains(&true));
}

#[tokio::test]
async fn an_unwritable_system_proxy_stops_xray() {
    let (s, f) = session();
    f.log().proxy_error = true;
    s.start(connect(Proxy, false)).await;
    assert_status(&s, Error, Some("system proxy: registry"));
    assert_eq!((f.seen().stops, f.seen().proxy.last().copied()), (1, Some(false)));
}

#[tokio::test]
async fn vpn_mode_never_touches_the_system_proxy() {
    let (s, f) = session();
    s.start(connect(Vpn, false)).await;
    s.stop().await;
    assert_eq!((f.seen().launches.clone(), f.seen().proxy.len()), (vec!["elevated"], 0));
}

#[tokio::test]
async fn a_failed_vpn_start_with_the_kill_switch_holds_the_tunnel_with_everything_dropped() {
    let (s, f) = session();
    f.log().start_errors.push_back("boom");
    s.start(connect(Vpn, true)).await;
    assert_status(&s, Blocked, Some("boom"));
    let log = f.log();
    assert_eq!((log.configs.len(), log.stops), (2, 0));
    assert_eq!(log.configs[1]["inbounds"], log.configs[0]["inbounds"]);
    assert_eq!(
        log.configs[1]["outbounds"],
        json!([{"tag": "block", "protocol": "blackhole"}])
    );
    assert!(log.configs[1].get("routing").is_none());
}

#[tokio::test]
async fn a_tunnel_that_cannot_even_be_held_ends_with_both_errors() {
    let (s, f) = session();
    f.log().start_errors.extend(["boom", "no tun"]);
    s.start(connect(Vpn, true)).await;
    assert_status(&s, Error, Some("boom; no tun"));
    assert_eq!(f.seen().stops, 1);
}

#[tokio::test]
async fn a_failed_vpn_start_without_the_kill_switch_stops() {
    let (s, f) = session();
    f.log().start_errors.push_back("boom");
    s.start(connect(Vpn, false)).await;
    assert_status(&s, Error, Some("boom"));
    assert_eq!((f.seen().configs.len(), f.seen().stops), (1, 1));
}

#[tokio::test]
async fn switching_servers_with_the_kill_switch_never_takes_the_tunnel_down() {
    let (s, f) = session();
    s.start(connect(Vpn, true)).await;
    s.set_target("s-b").await.unwrap();
    assert_eq!(
        (f.seen().target.as_str(), f.seen().configs.len(), f.seen().stops),
        ("s-b", 1, 0)
    );
    // New settings reach the same helper: no second prompt and no stop in between.
    s.start(connect(Vpn, true)).await;
    assert_eq!(
        (f.seen().launches.len(), f.seen().configs.len(), f.seen().stops),
        (1, 2, 0)
    );
    assert_status(&s, Connected, None);
}

#[tokio::test]
async fn changing_the_mode_stops_the_old_connection_first() {
    let (s, f) = session();
    s.start(connect(Proxy, false)).await;
    s.start(connect(Vpn, false)).await;
    assert_eq!((f.seen().proxy.clone(), f.seen().stops), (vec![true, false], 1));
    s.start(connect(Proxy, false)).await;
    assert_eq!((f.seen().proxy.clone(), f.seen().stops), (vec![true, false, true], 2));
}

#[tokio::test]
async fn a_declined_prompt_is_an_error_and_the_next_connection_works() {
    let (s, f) = session();
    for code in ["vpn-declined", "vpn-no-pkexec"] {
        f.log().launch_error = Some(code);
        s.start(connect(Vpn, true)).await;
        assert_status(&s, Error, Some(code));
        assert_eq!((f.seen().configs.len(), f.seen().proxy.len()), (0, 0));
    }
    f.log().launch_error = None;
    s.start(connect(Proxy, false)).await;
    assert_status(&s, Connected, None);
}

#[tokio::test]
async fn stop_during_the_admin_prompt_does_not_wait_and_stops_the_late_helper() {
    let engine = Fake::default();
    let (shown, answered) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let computer = Computer {
        engine: engine.clone(),
        prompt: Some((shown.clone(), answered.clone())),
    };
    let s = Session::new(computer, TICK);
    let starting = tokio::spawn({
        let s = s.clone();
        async move { s.start(connect(Vpn, true)).await }
    });
    shown.notified().await;
    tokio::time::timeout(Duration::from_secs(2), s.stop())
        .await
        .expect("stop waited for the prompt");
    answered.notify_one();
    starting.await.unwrap();
    assert_status(&s, Disconnected, None);
    assert_eq!((engine.seen().configs.len(), engine.seen().stops), (0, 1));
}

#[tokio::test]
async fn a_server_picked_during_the_admin_prompt_is_the_one_connected() {
    let engine = Fake::default();
    let (shown, answered) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let prompt = Some((shown.clone(), answered.clone()));
    let s = Session::new(
        Computer {
            engine: engine.clone(),
            prompt,
        },
        TICK,
    );
    let starting = tokio::spawn({
        let s = s.clone();
        async move { s.start(connect(Vpn, false)).await }
    });
    shown.notified().await;
    assert!(s.set_target("s-b").await.unwrap());
    answered.notify_one();
    starting.await.unwrap();
    assert_status(&s, Connected, None);
    assert_eq!(engine.seen().target, "s-b");
}

#[tokio::test]
async fn picking_a_server_asks_for_a_reconnect_only_when_nothing_gets_through_the_held_tunnel() {
    let (s, f) = session();
    f.log().start_errors.push_back("config-rejected");
    s.start(connect(Vpn, true)).await;
    assert!(!s.set_target("s-b").await.unwrap(), "the blackhole has no servers");
    s.start(connect(Vpn, true)).await;
    assert!(s.set_target("s-b").await.unwrap());
    assert_eq!((f.seen().target.as_str(), f.seen().stops), ("s-b", 0));
}

#[tokio::test(start_paused = true)]
async fn a_working_server_picked_while_blocked_unblocks_without_a_reconnect() {
    let (s, f) = session();
    s.start(connect(Vpn, true)).await;
    f.log().unreachable = true;
    checks(4).await;
    assert_status(&s, Blocked, Some("server unreachable"));
    f.log().unreachable = false;
    assert!(s.set_target("s-b").await.unwrap());
    checks(1).await;
    assert_status(&s, Connected, None);
    assert_eq!(f.seen().configs.len(), 1);
}

#[tokio::test]
async fn a_disconnect_wins_over_a_connection_that_was_still_being_prepared() {
    let (s, f) = session();
    let (first, second) = (s.reserve(), s.reserve());
    s.start_as(second, connect(Proxy, false)).await;
    s.start_as(first, connect(Vpn, false)).await;
    assert_eq!(
        f.seen().launches,
        ["local"],
        "an older request never replaces a newer one"
    );
    let late = s.reserve();
    s.stop().await;
    s.start_as(late, connect(Proxy, false)).await;
    assert_status(&s, Disconnected, None);
}

#[tokio::test]
async fn the_system_hears_when_each_elevated_helper_ended() {
    let (s, f) = session();
    s.start(connect(Vpn, false)).await;
    assert_eq!(f.seen().helpers_ended, 0);
    s.stop().await;
    assert_eq!(f.seen().helpers_ended, 1);
    s.start(connect(Proxy, false)).await;
    s.stop().await;
    assert_eq!(f.seen().helpers_ended, 1);
}

#[tokio::test]
async fn kill_switch_off_while_blocked_takes_the_tunnel_down() {
    let (s, f) = session();
    f.log().start_errors.push_back("lost");
    s.start(connect(Vpn, true)).await;
    s.set_kill_switch(false).await;
    assert_status(&s, Error, Some("lost"));
    assert_eq!(f.seen().stops, 1);
}

#[tokio::test]
async fn kill_switch_off_keeps_a_working_tunnel_even_after_an_earlier_error() {
    let (s, f) = session();
    f.log().start_errors.push_back("old failure");
    s.start(connect(Proxy, false)).await;
    s.start(connect(Vpn, true)).await;
    let stops = f.log().stops;
    s.set_kill_switch(false).await;
    assert_status(&s, Connected, None);
    assert_eq!(f.seen().stops, stops);
}

#[tokio::test(start_paused = true)]
async fn a_lost_server_shows_as_blocked_and_recovers() {
    let (s, f) = session();
    s.start(connect(Vpn, true)).await;
    f.log().unreachable = true;
    checks(2).await;
    assert_status(&s, Connected, None);
    checks(1).await;
    assert_status(&s, Blocked, Some("server unreachable"));
    assert_eq!(f.seen().stops, 0, "the tunnel stays");
    f.log().unreachable = false;
    checks(2).await;
    assert_status(&s, Connected, None);
}

#[tokio::test(start_paused = true)]
async fn the_kill_switch_checks_the_server_in_use_not_the_balancers_favourite() {
    let (s, f) = session();
    s.start(connect(Vpn, true)).await;
    checks(1).await;
    s.set_target("s-b").await.unwrap();
    checks(1).await;
    s.set_target("").await.unwrap();
    checks(1).await;
    let mut checked = f.log().checked.clone();
    checked.dedup();
    assert_eq!(checked, ["s-a", "s-b", "s-fastest"]);
}

#[tokio::test(start_paused = true)]
async fn turning_the_kill_switch_on_later_starts_watching_the_server() {
    let (s, f) = session();
    s.start(connect(Vpn, false)).await;
    f.log().unreachable = true;
    checks(6).await;
    assert_status(&s, Connected, None);
    s.set_kill_switch(true).await;
    checks(4).await;
    assert_status(&s, Blocked, Some("server unreachable"));
}

#[tokio::test(start_paused = true)]
async fn a_dead_xray_process_gives_the_system_proxy_back() {
    let (s, f) = session();
    s.start(connect(Proxy, false)).await;
    f.log().dead = true;
    checks(1).await;
    assert_status(&s, Connected, None);
    checks(2).await;
    assert_status(&s, Error, Some(CORE_STOPPED));
    assert_eq!(f.seen().proxy, [true, false]);
}

#[tokio::test(start_paused = true)]
async fn checks_of_an_old_connection_do_not_touch_the_new_one() {
    let (s, f) = session();
    s.start(connect(Proxy, false)).await;
    s.stop().await;
    f.log().dead = true;
    checks(5).await;
    assert_status(&s, Disconnected, None);
}

#[test]
fn the_probe_blocks_after_three_failures_and_reports_each_change_once() {
    let mut probe = Probe::default();
    let steps = [
        (false, None),
        (false, None),
        (false, Some(Blocked)),
        (false, None),
        (true, Some(Connected)),
        (true, None),
        (false, None),
        (true, None),
        (false, None),
        (false, None),
    ];
    for (i, (ok, want)) in steps.into_iter().enumerate() {
        assert_eq!(probe.record(ok), want, "step {i}");
    }
}
