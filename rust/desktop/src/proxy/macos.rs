//! The proxy settings of macOS, which belong to each network service (Wi-Fi, Ethernet…).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::process::Command;

use app_core::error::{AppError, Result};
use engine::desktop_config::{HTTP_PORT, SOCKS_PORT};
use serde::{Deserialize, Serialize};

const HOST: &str = "127.0.0.1";
const DIRECT: [&str; 7] = [
    "localhost",
    "*.local",
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
];
/// The part of networksetup's options that names each kind: -getwebproxy, -setwebproxystate…
const KINDS: [&str; 3] = ["webproxy", "securewebproxy", "socksfirewallproxy"];

pub struct SystemProxy;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    services: Vec<Service>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Service {
    name: String,
    /// In the order of KINDS.
    proxies: Vec<Proxy>,
    /// A script with proxy rules, if one was on.
    script: Option<String>,
    direct: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Proxy {
    on: bool,
    host: String,
    port: u16,
}

fn networksetup(arguments: &[&str]) -> Result<String> {
    let output = Command::new("/usr/sbin/networksetup").args(arguments).output()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    // It prints its errors to the standard output.
    if output.status.success() && !text.starts_with("** Error") {
        return Ok(text);
    }
    Err(AppError::other(format!("networksetup: {text}")))
}

/// All services, switched off ones too: they may come back while we are connected. A star marks
/// those, and the first line explains the star.
fn services(list: &str) -> Vec<String> {
    let names = list.lines().skip(1).map(|n| n.trim().trim_start_matches('*'));
    names.filter(|n| !n.is_empty()).map(Into::into).collect()
}

fn field<'a>(answer: &'a str, name: &str) -> &'a str {
    let value = |line: &'a str| line.strip_prefix(name)?.strip_prefix(':').map(str::trim);
    answer.lines().find_map(value).unwrap_or_default()
}

fn proxy(answer: &str) -> Proxy {
    Proxy {
        on: field(answer, "Enabled") == "Yes",
        host: field(answer, "Server").into(),
        port: field(answer, "Port").parse().unwrap_or(0),
    }
}

impl Proxy {
    /// Our own address is what a crashed version left, not the user's proxy.
    fn ours(&self) -> bool {
        self.host == HOST && (self.port == HTTP_PORT || self.port == SOCKS_PORT)
    }
}

/// One entry a line, or a sentence when there are none.
fn direct(answer: &str) -> Vec<String> {
    let entries = answer.lines().map(str::trim);
    entries
        .filter(|e| !e.is_empty() && !e.contains(' '))
        .map(Into::into)
        .collect()
}

impl SystemProxy {
    pub fn new() -> Self {
        Self
    }

    pub fn read(&self) -> Result<Saved> {
        let mut saved = Saved::default();
        for name in services(&networksetup(&["-listallnetworkservices"])?) {
            // A service that cannot be read cannot be pointed at us either.
            saved.services.extend(read(name).ok());
        }
        Ok(saved)
    }

    /// Some services, such as another VPN's, take no proxy; one that does is enough.
    pub fn point_at_us(&self) -> Result<()> {
        let (mut pointed, mut failed) = (false, Ok(()));
        for name in services(&networksetup(&["-listallnetworkservices"])?) {
            match point(&name) {
                Ok(()) => pointed = true,
                Err(err) => failed = Err(err),
            }
        }
        if pointed { Ok(()) } else { failed }
    }

    pub fn restore(&self, saved: &Saved) -> Result<()> {
        let mut failed = None;
        for name in services(&networksetup(&["-listallnetworkservices"])?) {
            let before = saved.services.iter().find(|s| s.name == name);
            // One that appeared meanwhile never pointed at us, unless a crashed version left it so.
            if before.is_none() && !points_at_us(&name) {
                continue;
            }
            // One service that refuses must not leave the others pointing at a closed port.
            if let Err(err) = restore(&name, &before.cloned().unwrap_or_default()) {
                failed = Some(err);
            }
        }
        failed.map_or(Ok(()), Err)
    }
}

fn read(name: String) -> Result<Service> {
    let ask = |option: &str| networksetup(&[&format!("-get{option}"), &name]);
    let mut proxies = Vec::new();
    for kind in KINDS {
        let found = proxy(&ask(kind)?);
        proxies.push(if found.ours() { Proxy::default() } else { found });
    }
    let script = ask("autoproxyurl")?;
    let script = (field(&script, "Enabled") == "Yes").then(|| field(&script, "URL").to_string());
    let direct = direct(&ask("proxybypassdomains")?);
    Ok(Service {
        proxies,
        script,
        direct,
        name,
    })
}

fn points_at_us(name: &str) -> bool {
    let ours = |kind: &&str| networksetup(&[&format!("-get{kind}"), name]).is_ok_and(|a| proxy(&a).ours());
    KINDS.iter().any(ours)
}

fn point(name: &str) -> Result<()> {
    let (http, socks) = (HTTP_PORT.to_string(), SOCKS_PORT.to_string());
    for (kind, port) in KINDS.iter().zip([&http, &http, &socks]) {
        networksetup(&[&format!("-set{kind}"), name, HOST, port])?;
    }
    networksetup(&["-setautoproxystate", name, "off"])?;
    let mut arguments = vec!["-setproxybypassdomains", name];
    arguments.extend(DIRECT);
    networksetup(&arguments).map(drop)
}

fn restore(name: &str, before: &Service) -> Result<()> {
    for (i, kind) in KINDS.iter().enumerate() {
        let proxy = before.proxies.get(i).cloned().unwrap_or_default();
        if !proxy.host.is_empty() {
            networksetup(&[&format!("-set{kind}"), name, &proxy.host, &proxy.port.to_string()])?;
        }
        // Setting an address turns the proxy on, so the state comes last.
        networksetup(&[&format!("-set{kind}state"), name, if proxy.on { "on" } else { "off" }])?;
    }
    if let Some(url) = &before.script {
        networksetup(&["-setautoproxyurl", name, url])?;
        networksetup(&["-setautoproxystate", name, "on"])?;
    }
    let mut arguments = vec!["-setproxybypassdomains", name];
    if before.direct.is_empty() {
        arguments.push("Empty");
    }
    arguments.extend(before.direct.iter().map(String::as_str));
    networksetup(&arguments).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answers_of_networksetup() {
        let list =
            "An asterisk (*) denotes that a network service is disabled.\nWi-Fi\n*Bluetooth PAN\nUSB 10/100 LAN\n";
        assert_eq!(services(list), ["Wi-Fi", "Bluetooth PAN", "USB 10/100 LAN"]);
        let on = proxy("Enabled: Yes\nServer: proxy.corp.example\nPort: 3128\nAuthenticated Proxy Enabled: 0");
        assert_eq!((on.on, on.host.as_str(), on.port), (true, "proxy.corp.example", 3128));
        assert_eq!(proxy("Enabled: No\nServer: \nPort: 0"), Proxy::default());
        assert!(proxy("Enabled: Yes\nServer: 127.0.0.1\nPort: 10809").ours());
        assert!(!proxy("Enabled: Yes\nServer: 127.0.0.1\nPort: 8080").ours());
        assert_eq!(direct("*.local\n169.254/16"), ["*.local", "169.254/16"]);
        assert!(direct("There aren't any bypass domains set on Wi-Fi.").is_empty());
    }

    /// Changes the machine it runs on, so only CI asks for it.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn the_users_proxy_comes_back() {
        let system = SystemProxy::new();
        let name = services(&networksetup(&["-listallnetworkservices"]).unwrap()).remove(0);
        networksetup(&["-setwebproxy", &name, "proxy.corp.example", "3128"]).unwrap();
        let before = system.read().unwrap();
        system.point_at_us().unwrap();
        let ours = proxy(&networksetup(&["-getsocksfirewallproxy", &name]).unwrap());
        assert!(ours.on && ours.ours(), "{ours:?}");
        // After a crash the next start must not take our address for the user's.
        assert!(system.read().unwrap().services[0].proxies.iter().all(|p| !p.ours()));
        system.restore(&before).unwrap();
        assert_eq!(system.read().unwrap(), before);
        networksetup(&["-setwebproxystate", &name, "off"]).unwrap();
    }
}
