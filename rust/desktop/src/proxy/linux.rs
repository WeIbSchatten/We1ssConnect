//! The desktop proxy of GNOME-based desktops (gsettings) and KDE (kwriteconfig). Programs that
//! ignore both can use SOCKS5 127.0.0.1:10808 directly.

use std::process::Command;

use app_core::error::{AppError, Result};
use engine::desktop_config::{HTTP_PORT, SOCKS_PORT};
use serde::{Deserialize, Serialize};

const GNOME: &str = "org.gnome.system.proxy";
const GNOME_KEYS: [(&str, &str); 8] = [
    (".http", "host"),
    (".http", "port"),
    (".https", "host"),
    (".https", "port"),
    (".socks", "host"),
    (".socks", "port"),
    ("", "ignore-hosts"),
    ("", "mode"),
];
const KDE_KEYS: [&str; 4] = ["httpProxy", "httpsProxy", "socksProxy", "ProxyType"];
const IGNORED: &str = "['localhost', '127.0.0.0/8', '::1', '10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16']";

pub struct SystemProxy;

/// Values in the order of the keys above; empty when the desktop has no such settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    gnome: Vec<String>,
    kde: Vec<String>,
}

fn run(program: &str, arguments: &[&str]) -> Result<String> {
    let output = Command::new(program).args(arguments).output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().into());
    }
    Err(AppError::other(format!(
        "{program}: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

fn installed(program: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

/// The config tools' version suffix when this is a KDE session.
fn kde() -> Option<&'static str> {
    let session = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let versions = ["6", "5"].into_iter();
    session
        .split(':')
        .any(|d| d == "KDE")
        .then(|| versions.into_iter().find(|v| installed(&format!("kwriteconfig{v}"))))?
}

fn kde_arguments(key: &str) -> [&str; 6] {
    ["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key]
}

/// The saved values as arguments for the tools.
fn values(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

impl SystemProxy {
    pub fn new() -> Self {
        Self
    }

    pub fn read(&self) -> Result<Saved> {
        let mut saved = Saved::default();
        if installed("gsettings") {
            for (schema, key) in GNOME_KEYS {
                saved
                    .gnome
                    .push(run("gsettings", &["get", &format!("{GNOME}{schema}"), key])?);
            }
            // Our own address is what a crashed version left, not the user's proxy.
            let ours = saved.gnome[0] == "'127.0.0.1'" && saved.gnome[1] == HTTP_PORT.to_string();
            if ours {
                saved.gnome.clear();
            }
        }
        if let Some(version) = kde() {
            for key in KDE_KEYS {
                saved
                    .kde
                    .push(run(&format!("kreadconfig{version}"), &kde_arguments(key)).unwrap_or_default());
            }
            if saved.kde[0] == format!("http://127.0.0.1 {HTTP_PORT}") {
                saved.kde.clear();
            }
        }
        Ok(saved)
    }

    pub fn point_at_us(&self) -> Result<()> {
        if !installed("gsettings") && kde().is_none() {
            return Err(AppError::other(format!(
                "no gsettings or kwriteconfig: set the proxy to 127.0.0.1:{HTTP_PORT} (HTTP) or {SOCKS_PORT} (SOCKS5) by hand"
            )));
        }
        let (http, socks) = (HTTP_PORT.to_string(), SOCKS_PORT.to_string());
        let host = "127.0.0.1";
        let gnome = [host, &http, host, &http, host, &socks, IGNORED, "manual"];
        let web = format!("http://127.0.0.1 {HTTP_PORT}");
        let kde = [&web, &web, &format!("socks://127.0.0.1 {SOCKS_PORT}"), "1"];
        write(&gnome, &kde)
    }

    pub fn restore(&self, saved: &Saved) -> Result<()> {
        let (mut gnome, mut kde) = (values(&saved.gnome), values(&saved.kde));
        // Nothing to go back to means no proxy; only the last key, the mode, has to say so.
        if gnome.len() != GNOME_KEYS.len() {
            gnome = vec!["none"];
        }
        if kde.len() != KDE_KEYS.len() || kde[3].is_empty() {
            kde = vec!["0"];
        }
        write(&gnome, &kde)
    }
}

/// Writes values for the last keys of each list, so the mode always comes last.
fn write(gnome: &[&str], kde_values: &[&str]) -> Result<()> {
    if installed("gsettings") {
        for ((schema, key), value) in GNOME_KEYS[GNOME_KEYS.len() - gnome.len()..].iter().zip(gnome) {
            run("gsettings", &["set", &format!("{GNOME}{schema}"), key, value])?;
        }
    }
    if let Some(version) = kde() {
        for (key, value) in KDE_KEYS[KDE_KEYS.len() - kde_values.len()..].iter().zip(kde_values) {
            let mut arguments = kde_arguments(key).to_vec();
            arguments.push(value);
            run(&format!("kwriteconfig{version}"), &arguments)?;
        }
    }
    Ok(())
}
