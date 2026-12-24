//! What the app stores. Field names are those of the `state.v1` JSON every released version wrote.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::rules::CustomRules;

/// An Xray outbound, kept as the JSON Xray itself reads.
pub type Outbound = Value;

/// The pseudo-server that lets the balancer pick the fastest one.
pub const AUTO_ID: &str = "auto";

/// JavaScript has one number type, so a stored whole number may carry a fraction.
fn whole<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    f64::deserialize(d).map(|n| n as i64)
}

fn maybe_whole<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.map(|n| n as i64))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub outbound: Outbound,
    /// Last measured delay in ms; -1 when the server did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "maybe_whole")]
    pub ping: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UserInfo {
    #[serde(default, deserialize_with = "whole")]
    pub upload: i64,
    #[serde(default, deserialize_with = "whole")]
    pub download: i64,
    #[serde(default, deserialize_with = "whole")]
    pub total: i64,
    /// Unix seconds; 0 when the subscription never expires.
    #[serde(default, deserialize_with = "whole")]
    pub expire: i64,
}

/// A login to the panel's client portal; only the device token is kept, never the password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub base: String,
    pub login: String,
    pub token: String,
    /// The token was revoked (password changed, access revoked): the user has to log in again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("base", &self.base)
            .field("expired", &self.expired)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Subscription URL; absent for servers added from share links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "whole")]
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_info: Option<UserInfo>,
    #[serde(default)]
    pub servers: Vec<Server>,
    /// Telegram proxy links from the subscription: MTProto and Web Proxy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub telegram: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Account>,
    /// The panel's policy for company clients: connect through "Auto", show no servers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restricted: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppMode {
    #[default]
    All,
    Include,
    Exclude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DnsProvider {
    #[default]
    Cloudflare,
    Google,
    Quad9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BalancerStrategy {
    #[default]
    LeastPing,
    RoundRobin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PingMode {
    #[default]
    Server,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DesktopMode {
    #[default]
    Proxy,
    Vpn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub force_chrome_fingerprint: bool,
    pub bypass_lan: bool,
    pub auto_ping: bool,
    pub app_mode: AppMode,
    pub apps: Vec<String>,
    pub ru_direct: bool,
    pub block_ads: bool,
    pub custom_rules: CustomRules,
    pub dns: DnsProvider,
    pub dns_over_https: bool,
    pub ipv6: bool,
    pub fragment: bool,
    pub mux: bool,
    pub auto_update: bool,
    pub balancer: BalancerStrategy,
    pub theme: String,
    pub style: String,
    pub language: String,
    pub show_full_ip: bool,
    pub ping_mode: PingMode,
    pub kill_switch: bool,
    pub desktop_mode: DesktopMode,
    /// macOS 26 and newer: the window is Liquid Glass.
    pub transparency: bool,
    /// iOS: the user has read what data the app handles, which comes before anything else.
    pub data_notice_seen: bool,
    /// Settings a newer version wrote survive a downgrade.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            force_chrome_fingerprint: true,
            bypass_lan: true,
            auto_ping: true,
            app_mode: AppMode::default(),
            apps: Vec::new(),
            ru_direct: false,
            block_ads: false,
            custom_rules: CustomRules::default(),
            dns: DnsProvider::default(),
            dns_over_https: false,
            ipv6: false,
            fragment: false,
            mux: false,
            auto_update: true,
            balancer: BalancerStrategy::default(),
            theme: "system".into(),
            style: "ocean".into(),
            language: "ru".into(),
            show_full_ip: false,
            ping_mode: PingMode::default(),
            kill_switch: false,
            desktop_mode: DesktopMode::default(),
            transparency: true,
            data_notice_seen: false,
            other: Map::new(),
        }
    }
}
