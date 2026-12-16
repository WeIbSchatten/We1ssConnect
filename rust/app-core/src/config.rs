//! Builds the Xray config from the user's servers and settings.

use serde::Serialize;
use serde_json::{Value, json};

use crate::model::{BalancerStrategy, DnsProvider, Outbound, Server, Settings};
use crate::rules::{parse_entries, uses_geo};

/// Server outbounds are tagged "s-<id>"; the observatory and balancer select them by prefix.
pub const SERVER_PREFIX: &str = "s-";
pub const BALANCER: &str = "main";
pub const PING_URL: &str = "https://www.gstatic.com/generate_204";

const PRIVATE_IPS: [&str; 9] = [
    "10.0.0.0/8",
    "100.64.0.0/10",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "fc00::/7",
    "fe80::/10",
    "::1/128",
];
const RU_DOMAINS: [&str; 4] = ["geosite:category-ru", "domain:ru", "domain:su", "domain:xn--p1ai"];
/// Yandex DNS answers Russian domains with addresses close to the user.
const RU_DNS: &str = "77.88.8.8";
const ADS: &str = "geosite:category-ads-all";
const FRAGMENT: &str = "fragment";

pub fn server_tag(id: &str) -> String {
    format!("{SERVER_PREFIX}{id}")
}

pub fn server_id_from_tag(tag: &str) -> Option<&str> {
    tag.strip_prefix(SERVER_PREFIX)
}

/// Splits the TLS ClientHello into small pieces; servers dial through it.
fn fragment_outbound() -> Value {
    json!({
        "tag": FRAGMENT,
        "protocol": "freedom",
        "settings": {"fragment": {"packets": "tlshello", "length": "100-200", "interval": "10-20"}},
    })
}

fn resolver(dns: DnsProvider) -> (&'static str, &'static str) {
    match dns {
        DnsProvider::Cloudflare => ("1.1.1.1", "https://1.1.1.1/dns-query"),
        DnsProvider::Google => ("8.8.8.8", "https://8.8.8.8/dns-query"),
        DnsProvider::Quad9 => ("9.9.9.9", "https://9.9.9.9/dns-query"),
    }
}

/// Whether the routing needs geoip.dat and geosite.dat.
pub fn needs_geo(settings: &Settings) -> bool {
    settings.ru_direct || settings.block_ads || uses_geo(&settings.custom_rules)
}

fn is_geo(entry: &str) -> bool {
    ["geosite:", "geoip:", "ext:"].iter().any(|p| entry.starts_with(p))
}

fn ru_domains(geo: bool) -> Vec<&'static str> {
    RU_DOMAINS.into_iter().filter(|d| geo || !is_geo(d)).collect()
}

// Block first, then through the VPN, then direct: a proxy entry can carve an exception out of
// a direct one (geoip:ru direct, geosite:youtube through the VPN).
fn custom_rules(settings: &Settings, geo: bool) -> Vec<Value> {
    let custom = &settings.custom_rules;
    let targets = [
        (&custom.block, "outboundTag", "block"),
        (&custom.proxy, "balancerTag", BALANCER),
        (&custom.direct, "outboundTag", "direct"),
    ];
    let mut rules = Vec::new();
    for (entries, key, target) in targets {
        let parsed = parse_entries(entries);
        for (field, mut list) in [("domain", parsed.domain), ("ip", parsed.ip)] {
            list.retain(|entry| geo || !is_geo(entry));
            if !list.is_empty() {
                rules.push(json!({"type": "field", field: list, key: target}));
            }
        }
    }
    rules
}

fn stream<'a>(outbound: &'a Outbound, key: &str) -> Option<&'a str> {
    outbound["streamSettings"][key].as_str()
}

fn network(outbound: &Outbound) -> &str {
    stream(outbound, "network").unwrap_or("raw")
}

fn protocol(outbound: &Outbound) -> &str {
    outbound["protocol"].as_str().unwrap_or_default()
}

fn is_tcp_tls(outbound: &Outbound) -> bool {
    protocol(outbound) != "hysteria"
        && matches!(stream(outbound, "security"), Some("tls" | "reality"))
        && !matches!(network(outbound), "kcp" | "mkcp" | "quic")
}

fn can_mux(outbound: &Outbound) -> bool {
    if !matches!(protocol(outbound), "vless" | "vmess" | "trojan" | "shadowsocks")
        || matches!(network(outbound), "xhttp" | "splithttp")
    {
        return false;
    }
    // XTLS Vision does not work over mux.
    let has_flow = |v: &Value| v["flow"].as_str().is_some_and(|flow| !flow.is_empty());
    let settings = &outbound["settings"];
    let users = settings["vnext"][0]["users"].as_array();
    !has_flow(settings) && !users.is_some_and(|users| users.iter().any(has_flow))
}

/// The outbound as it will run: tagged, with the Reality fingerprint fixed and the chosen tweaks.
pub fn prepare_outbound(outbound: &Outbound, settings: &Settings, tag: &str) -> Outbound {
    let mut out = outbound.clone();
    if !out.is_object() {
        return out;
    }
    out["tag"] = tag.into();
    if settings.force_chrome_fingerprint
        && stream(outbound, "security") == Some("reality")
        && outbound["streamSettings"]["realitySettings"].is_object()
    {
        out["streamSettings"]["realitySettings"]["fingerprint"] = "chrome".into();
    }
    if settings.fragment && is_tcp_tls(outbound) {
        if !outbound["streamSettings"]["sockopt"].is_object() {
            out["streamSettings"]["sockopt"] = json!({});
        }
        out["streamSettings"]["sockopt"]["dialerProxy"] = FRAGMENT.into();
    }
    if settings.mux && can_mux(outbound) {
        out["mux"] = json!({"enabled": true, "concurrency": 8, "xudpConcurrency": 8, "xudpProxyUDP443": "reject"});
    }
    out
}

fn dns_config(settings: &Settings, geo: bool) -> Value {
    let (ip, doh) = resolver(settings.dns);
    let mut servers = vec![json!(if settings.dns_over_https { doh } else { ip })];
    if settings.ru_direct {
        servers.insert(
            0,
            json!({"address": RU_DNS, "domains": ru_domains(geo), "skipFallback": true}),
        );
    }
    let strategy = if settings.ipv6 { "UseIP" } else { "UseIPv4" };
    let mut dns = json!({"servers": servers, "queryStrategy": strategy});
    if settings.block_ads && geo {
        // "#3" answers NXDOMAIN: ads fail even where routing sees only an address.
        dns["hosts"] = json!({ADS: "#3"});
    }
    dns
}

/// Full Xray config for the VPN: TUN in, every server out behind one balancer, so the app can pin
/// any server without a restart. `fallback` serves until the first measurements arrive; `geo` is
/// false when the rule files are missing, and their entries are left out so Xray still starts.
pub fn build_vpn_config(servers: &[Server], fallback: &Server, settings: &Settings, geo: bool) -> Value {
    let mut rules = vec![json!({"type": "field", "inboundTag": ["tun-in"], "port": "53", "outboundTag": "dns-out"})];
    if settings.bypass_lan {
        rules.push(json!({"type": "field", "ip": PRIVATE_IPS, "outboundTag": "direct"}));
    }
    let custom = custom_rules(settings, geo);
    // geoip rules need an address; sniffed domains are resolved only when no domain rule matched.
    let resolve = settings.ru_direct || custom.iter().any(|rule| rule.get("ip").is_some());
    rules.extend(custom);
    if settings.block_ads && geo {
        rules.push(json!({"type": "field", "domain": [ADS], "outboundTag": "block"}));
    }
    if settings.ru_direct {
        let ips = if geo { vec!["geoip:ru", RU_DNS] } else { vec![RU_DNS] };
        rules.push(json!({"type": "field", "domain": ru_domains(geo), "outboundTag": "direct"}));
        rules.push(json!({"type": "field", "ip": ips, "outboundTag": "direct"}));
    }
    // Everything else, including Xray's own DNS queries, goes through the balancer.
    rules.push(json!({"type": "field", "network": "tcp,udp", "balancerTag": BALANCER}));

    let mut outbounds: Vec<Value> = servers
        .iter()
        .map(|s| prepare_outbound(&s.outbound, settings, &server_tag(&s.id)))
        .collect();
    outbounds.push(json!({"tag": "direct", "protocol": "freedom"}));
    outbounds.push(json!({"tag": "block", "protocol": "blackhole"}));
    outbounds.push(json!({"tag": "dns-out", "protocol": "dns"}));
    if settings.fragment {
        outbounds.push(fragment_outbound());
    }
    // Xray spells the strategies in lower case.
    let strategy = match settings.balancer {
        BalancerStrategy::RoundRobin => "roundrobin",
        BalancerStrategy::LeastPing => "leastPing",
    };

    json!({
        "log": {"loglevel": "warning"},
        "stats": {},
        "policy": {"system": {"statsOutboundUplink": true, "statsOutboundDownlink": true}},
        "dns": dns_config(settings, geo),
        "inbounds": [{
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {"name": "tun0", "mtu": 1500},
            "sniffing": {"enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true},
        }],
        "outbounds": outbounds,
        "observatory": {
            "subjectSelector": [SERVER_PREFIX],
            "probeUrl": PING_URL,
            "probeInterval": "30s",
            "enableConcurrency": true,
        },
        "routing": {
            "domainStrategy": if resolve { "IPIfNonMatch" } else { "AsIs" },
            "balancers": [{
                "tag": BALANCER,
                "selector": [SERVER_PREFIX],
                "strategy": {"type": strategy},
                "fallbackTag": server_tag(&fallback.id),
            }],
            "rules": rules,
        },
    })
}

/// Minimal config for one delay test: just the outbound to measure.
pub fn build_ping_config(outbound: &Outbound, settings: &Settings) -> Value {
    let mut outbounds = vec![prepare_outbound(outbound, settings, "proxy")];
    if settings.fragment {
        outbounds.push(fragment_outbound());
    }
    json!({"outbounds": outbounds})
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    /// Reached over UDP only (Hysteria2, mKCP), so it is pinged with ICMP instead of a TCP connect.
    pub udp: bool,
}

pub fn server_endpoint(outbound: &Outbound) -> Option<Endpoint> {
    let settings = &outbound["settings"];
    let nested = [&settings["vnext"][0], &settings["servers"][0]]
        .into_iter()
        .find(|v| v.is_object());
    let field = |key: &str| settings.get(key).or_else(|| nested.and_then(|n| n.get(key)));
    let host = field("address")?.as_str().filter(|h| !h.is_empty())?;
    // Xray's link converter leaves an IPv6 address in its brackets.
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let port = match field("port") {
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        Some(value) => value.as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0),
        None => 0,
    };
    Some(Endpoint {
        host: host.into(),
        port: if port == 0 { 443 } else { port },
        udp: protocol(outbound) == "hysteria" || matches!(network(outbound), "kcp" | "mkcp"),
    })
}

pub fn protocol_label(outbound: &Outbound) -> String {
    let name = match protocol(outbound) {
        "hysteria" => "hysteria2",
        other => other,
    };
    match stream(outbound, "security") {
        Some(security) if !security.is_empty() && security != "none" => format!("{name} · {security}"),
        _ => name.into(),
    }
}
