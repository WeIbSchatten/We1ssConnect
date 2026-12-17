//! Delay to a server's own address, outside the tunnel.

use std::net::SocketAddr;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use app_core::config::Endpoint;
use regex::bytes::Regex;
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;

const PARALLEL: usize = 16;

/// The delay to each server in ms, -1 when it did not answer: the best of two TCP connects, or
/// the system ping for UDP-only servers (Hysteria2).
pub async fn measure(targets: Vec<Option<Endpoint>>, limit: Duration) -> Vec<i64> {
    let mut out = vec![-1; targets.len()];
    let slots = Arc::new(Semaphore::new(PARALLEL));
    let mut jobs = JoinSet::new();
    for (i, target) in targets.into_iter().enumerate() {
        let Some(target) = target else { continue };
        let slots = slots.clone();
        jobs.spawn(async move {
            let _slot = slots.acquire().await;
            (i, one(&target, limit).await)
        });
    }
    while let Some(done) = jobs.join_next().await {
        if let Ok((i, Some(ms))) = done {
            out[i] = ms;
        }
    }
    out
}

async fn one(target: &Endpoint, limit: Duration) -> Option<i64> {
    // Name resolution is not part of the delay to the server.
    let mut found = timeout(limit, tokio::net::lookup_host((target.host.as_str(), target.port)))
        .await
        .ok()?
        .ok()?;
    let address = found.next()?;
    if target.udp {
        return system_ping(address, limit).await;
    }
    let mut best = None;
    for _ in 0..2 {
        let start = Instant::now();
        if let Ok(Ok(_)) = timeout(limit, TcpStream::connect(address)).await {
            let ms = start.elapsed().as_millis() as i64;
            best = Some(best.map_or(ms, |b: i64| b.min(ms)));
        }
    }
    best
}

async fn system_ping(address: SocketAddr, limit: Duration) -> Option<i64> {
    let mut command = Command::new("ping");
    if cfg!(windows) {
        command.args(["-n", "2", "-w", &limit.as_millis().to_string()]);
    } else if cfg!(target_os = "macos") {
        command.args(["-c", "2", "-W", &limit.as_millis().to_string()]);
    } else {
        command.args(["-c", "2", "-W", &limit.as_secs().max(1).to_string()]);
    }
    crate::process::hide_window(&mut command);
    let output = command
        .arg(address.ip().to_string())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    best_time(&output.stdout)
}

/// "time=23.4 ms", "time<1ms", "время=23мс": the unit tells the time from bytes= and TTL=. A
/// Russian Windows prints it in code page 866, which the second alternative spells in bytes.
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)[=<]\s*([0-9]+(?:[.,][0-9]+)?)\s*(?:ms|\xD0\xBC\xD1\x81|\xAC\xE1|\xEC\xF1)")
        .expect("the pattern is a constant")
});

pub fn best_time(output: &[u8]) -> Option<i64> {
    TIME.captures_iter(output)
        .filter_map(|m| String::from_utf8_lossy(&m[1]).replace(',', ".").parse::<f64>().ok())
        .map(|ms| ms.round() as i64)
        .min()
}
