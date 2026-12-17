//! Turns the shared config (TUN inbound) into one for the desktop.

use std::path::Path;

use serde_json::{Value, json};

/// Local ports the system proxy points at.
pub const SOCKS_PORT: u16 = 10808;
pub const HTTP_PORT: u16 = 10809;

// The TUN's addresses in VPN mode. Its DNS is the gateway plus one, which Xray's Linux DNS
// takeover hands to the system resolver and Windows' WFP rule requires.
const TUN_GATEWAY4: &str = "172.19.0.1/30";
const TUN_GATEWAY6: &str = "fdfe:dcba:9876::1/126";
const TUN_DNS: &str = "172.19.0.2";
const TUN_NAME: &str = "We1ssConnect";
/// macOS names its tunnels itself and only lets the number be chosen.
const TUN_NAME_MACOS: &str = "utun88";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    /// `resolved`: systemd-resolved manages DNS, so Xray may take it over.
    Linux {
        resolved: bool,
    },
    Macos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inbounds {
    /// SOCKS and HTTP on localhost for the system proxy.
    Proxy,
    /// A system-wide TUN.
    Tun { os: Os, ipv6: bool },
}

pub fn desktop_config(mut shared: Value, geo_dir: &Path, inbounds: Inbounds) -> Value {
    // "tun-in" keeps the tag the shared routing rules refer to.
    shared["inbounds"] = match inbounds {
        Inbounds::Tun { os, ipv6 } => {
            json!([{"tag": "tun-in", "protocol": "tun", "port": 0, "settings": tun_settings(os, ipv6)}])
        }
        Inbounds::Proxy => {
            let sniffing = json!({"enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true});
            json!([
                {
                    "tag": "tun-in", "protocol": "socks", "listen": "127.0.0.1", "port": SOCKS_PORT,
                    "settings": {"udp": true, "auth": "noauth"}, "sniffing": sniffing,
                },
                {"tag": "http-in", "protocol": "http", "listen": "127.0.0.1", "port": HTTP_PORT, "sniffing": sniffing},
            ])
        }
    };
    shared["env"] = json!({"xray.location.asset": geo_dir.to_string_lossy()});
    shared
}

fn tun_settings(os: Os, ipv6: bool) -> Value {
    let (mut gateway, mut routes) = (vec![TUN_GATEWAY4], vec!["0.0.0.0/0"]);
    if ipv6 {
        gateway.push(TUN_GATEWAY6);
        routes.push("::/0");
    }
    let mut settings = json!({
        "name": TUN_NAME, "mtu": 1500, "gateway": gateway, "dns": [TUN_DNS], "autoSystemRoutingTable": routes,
    });
    match os {
        // Like on Android, IPv6 goes into the tunnel even when it is off: nothing else would stop it
        // from going around. The helper hands the gateway to the system as its DNS server.
        Os::Macos => {
            settings["name"] = TUN_NAME_MACOS.into();
            settings["autoSystemRoutingTable"] = json!(["0.0.0.0/0", "::/0"]);
        }
        // Without IPv6 routes into the TUN, "misconfigtun" stops IPv6 from going around it.
        Os::Windows if ipv6 => settings["autoSystemWfpBlockLeak"] = json!(["dns"]),
        Os::Windows => settings["autoSystemWfpBlockLeak"] = json!(["dns", "misconfigtun"]),
        Os::Linux { resolved: true } => settings["autoSystemDnsToGateway"] = true.into(),
        Os::Linux { resolved: false } => {}
    }
    settings
}

/// Keeps a VPN config's TUN, and with it the routes, while every packet is dropped: the kill
/// switch holds the line when the real config cannot start. Names are asked into the void too: Xray
/// takes over the system's DNS on Linux only when port 53 leads to a DNS outbound, and without that
/// it would not start at all.
pub fn blackhole_config(vpn: &Value) -> Value {
    json!({
        "inbounds": vpn["inbounds"],
        "dns": {"servers": ["1.1.1.1"]},
        "outbounds": [{"tag": "block", "protocol": "blackhole"}, {"tag": "dns-out", "protocol": "dns"}],
        "routing": {"rules": [{"type": "field", "inboundTag": ["tun-in"], "port": "53", "outboundTag": "dns-out"}]},
        "env": vpn["env"],
    })
}
