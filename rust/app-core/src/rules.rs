//! The user's own routing entries, in Xray's spelling: geosite:/geoip: categories, prefixed and
//! plain domains, IP addresses and subnets.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomRules {
    /// Through the VPN even when a direct rule or preset would match.
    pub proxy: Vec<String>,
    pub direct: Vec<String>,
    pub block: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Parsed {
    pub domain: Vec<String>,
    pub ip: Vec<String>,
    pub invalid: Vec<String>,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is a constant")
}

static CATEGORY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[a-z0-9][a-z0-9._!-]*$"));
static DOMAIN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([a-z0-9-]+\.)+[a-z0-9-]+$"));
static IPV4: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^([0-9]{1,3})\.([0-9]{1,3})\.([0-9]{1,3})\.([0-9]{1,3})(?:/([0-9]{1,2}))?$"));
static IPV6: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^[0-9a-f:]*:[0-9a-f:.]*(/[0-9]{1,3})?$"));
static DIGITS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9./]+$"));

fn is_ipv4(text: &str) -> bool {
    let Some(m) = IPV4.captures(text) else { return false };
    let number = |i: usize| m.get(i).map_or(0, |g| g.as_str().parse::<u32>().unwrap_or(u32::MAX));
    (1..=4).all(|i| number(i) <= 255) && number(5) <= 32
}

pub fn parse_entries(lines: &[String]) -> Parsed {
    let mut out = Parsed::default();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_lowercase();
        let prefix = lower.find(':').map_or("", |i| &lower[..=i]);
        match prefix {
            // Attributes such as geosite:google@cn are not in the rule-sets the router uses.
            "geosite:" | "geoip:" => {
                let list = match (CATEGORY.is_match(&lower[prefix.len()..]), prefix) {
                    (false, _) => {
                        out.invalid.push(line.into());
                        continue;
                    }
                    (true, "geosite:") => &mut out.domain,
                    (true, _) => &mut out.ip,
                };
                list.push(lower);
            }
            "domain:" | "full:" | "keyword:" | "regexp:" if line.len() > prefix.len() => {
                out.domain.push(format!("{prefix}{}", &line[prefix.len()..]));
            }
            _ if is_ipv4(line) || IPV6.is_match(line) => out.ip.push(line.into()),
            _ if DIGITS.is_match(line) => out.invalid.push(line.into()),
            _ => {
                let domain = lower.strip_prefix("*.").unwrap_or(&lower);
                if DOMAIN.is_match(domain) {
                    out.domain.push(format!("domain:{domain}"));
                } else {
                    out.invalid.push(line.into());
                }
            }
        }
    }
    out
}

pub fn uses_geo(rules: &CustomRules) -> bool {
    [&rules.proxy, &rules.direct, &rules.block]
        .into_iter()
        .flatten()
        .any(|entry| {
            let entry = entry.trim_start().to_ascii_lowercase();
            entry.starts_with("geosite:") || entry.starts_with("geoip:")
        })
}

pub fn describe_entries(entries: &[String]) -> String {
    let shown = entries.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    match entries.len().saturating_sub(3) {
        0 => shown,
        more => format!("{shown} +{more}"),
    }
}
