use app_core::config::{Endpoint, build_vpn_config};
use app_core::model::Server;
use engine::desktop_config::{Inbounds, Os, blackhole_config, desktop_config};
use engine::elevate::{DECLINED, exit_error};
use engine::ping::{best_time, measure};
use serde_json::{Value, json};
use std::time::Duration;

fn build(inbounds: Inbounds) -> Value {
    let shared = json!({"inbounds": [{"protocol": "tun"}], "outbounds": [{"tag": "s-a"}], "routing": {"rules": []}});
    desktop_config(shared, "/data/geo".as_ref(), inbounds)
}

fn tun(os: Os, ipv6: bool) -> Value {
    let config = build(Inbounds::Tun { os, ipv6 });
    let inbounds = config["inbounds"].as_array().unwrap();
    assert_eq!(
        (inbounds.len(), &inbounds[0]["tag"], &inbounds[0]["protocol"]),
        (1, &json!("tun-in"), &json!("tun"))
    );
    inbounds[0]["settings"].clone()
}

#[test]
fn proxy_mode_listens_on_localhost_only() {
    let config = build(Inbounds::Proxy);
    let shown: Vec<_> = config["inbounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| json!([i["tag"], i["protocol"], i["listen"], i["port"]]))
        .collect();
    assert_eq!(
        shown,
        [
            json!(["tun-in", "socks", "127.0.0.1", 10808]),
            json!(["http-in", "http", "127.0.0.1", 10809])
        ]
    );
    assert_eq!(
        (&config["outbounds"][0]["tag"], &config["env"]["xray.location.asset"]),
        (&json!("s-a"), &json!("/data/geo"))
    );
}

#[test]
fn the_tunnel_takes_ipv6_only_when_it_is_on() {
    let off = tun(Os::Linux { resolved: true }, false);
    assert_eq!(off["gateway"], json!(["172.19.0.1/30"]));
    assert_eq!(
        (&off["dns"], &off["name"]),
        (&json!(["172.19.0.2"]), &json!("We1ssConnect"))
    );
    assert_eq!(off["autoSystemRoutingTable"], json!(["0.0.0.0/0"]));
    let on = tun(Os::Linux { resolved: true }, true);
    assert_eq!(on["gateway"], json!(["172.19.0.1/30", "fdfe:dcba:9876::1/126"]));
    assert_eq!(on["autoSystemRoutingTable"], json!(["0.0.0.0/0", "::/0"]));
}

#[test]
fn each_system_gets_its_own_leak_protection() {
    for (os, ipv6, wfp, dns) in [
        (Os::Windows, false, json!(["dns", "misconfigtun"]), Value::Null),
        (Os::Windows, true, json!(["dns"]), Value::Null),
        (Os::Linux { resolved: true }, false, Value::Null, json!(true)),
        (Os::Linux { resolved: false }, false, Value::Null, Value::Null),
        (Os::Macos, false, Value::Null, Value::Null),
    ] {
        let settings = tun(os, ipv6);
        assert_eq!(
            (&settings["autoSystemWfpBlockLeak"], &settings["autoSystemDnsToGateway"]),
            (&wfp, &dns),
            "{os:?} {ipv6}"
        );
    }
}

#[test]
fn on_macos_ipv6_never_goes_around_the_tunnel() {
    for ipv6 in [false, true] {
        let settings = tun(Os::Macos, ipv6);
        assert_eq!(settings["autoSystemRoutingTable"], json!(["0.0.0.0/0", "::/0"]));
        assert_eq!(settings["name"], "utun88");
    }
}

#[test]
fn the_blackhole_keeps_the_tunnel_and_nothing_else() {
    let vpn = build(Inbounds::Tun {
        os: Os::Windows,
        ipv6: false,
    });
    let hold = blackhole_config(&vpn);
    assert_eq!((&hold["inbounds"], &hold["env"]), (&vpn["inbounds"], &vpn["env"]));
    // The first outbound takes whatever no rule names, the lookups of the DNS outbound included.
    assert_eq!(hold["outbounds"][0], json!({"tag": "block", "protocol": "blackhole"}));
    assert_eq!(hold["outbounds"][1], json!({"tag": "dns-out", "protocol": "dns"}));
    assert_eq!(hold["outbounds"].as_array().unwrap().len(), 2);
}

/// core/helper/config_test.go feeds these files to Xray's own parser.
#[test]
fn the_configs_xray_checks_are_the_ones_we_make() {
    let id = "11111111-2222-4333-8444-000000000001";
    let (tls, key) = (
        json!({"serverName": "a.example"}),
        "xTmmCwxH6dcCvSGbzLo3JL4KQrRUXPB0-cEJN_TXbSM",
    );
    let outbounds = [
        json!({"protocol": "vless", "settings": {"address": "a.example", "port": 443, "id": id, "encryption": "none", "flow": "xtls-rprx-vision"},
            "streamSettings": {"network": "raw", "security": "reality", "realitySettings": {"fingerprint": "ios", "serverName": "a.example", "password": key, "shortId": "ab"}}}),
        json!({"protocol": "vless", "settings": {"address": "a.example", "port": 443, "id": id, "encryption": "none"},
            "streamSettings": {"network": "xhttp", "security": "tls", "tlsSettings": tls, "xhttpSettings": {"path": "/x"}}}),
        json!({"protocol": "trojan", "settings": {"address": "a.example", "port": 443, "password": "p"},
            "streamSettings": {"network": "ws", "security": "tls", "tlsSettings": tls}}),
        json!({"protocol": "shadowsocks", "settings": {"address": "a.example", "port": 8388, "method": "aes-256-gcm", "password": "p"}}),
    ];
    let servers: Vec<Server> = outbounds
        .into_iter()
        .enumerate()
        .map(|(i, outbound)| Server {
            id: i.to_string(),
            name: i.to_string(),
            outbound,
            ping: None,
        })
        .collect();
    let settings = json!({
        "ruDirect": true, "blockAds": true, "fragment": true, "mux": true, "ipv6": true, "dnsOverHttps": true,
        "balancer": "roundRobin",
        "customRules": {"proxy": ["example.com"], "direct": ["10.20.0.0/16"], "block": ["keyword:tracker"]},
    });
    let shared = build_vpn_config(&servers, &servers[0], &serde_json::from_value(settings).unwrap(), false);
    let mut made = [
        ("proxy", Inbounds::Proxy),
        (
            "windows",
            Inbounds::Tun {
                os: Os::Windows,
                ipv6: true,
            },
        ),
        (
            "linux",
            Inbounds::Tun {
                os: Os::Linux { resolved: true },
                ipv6: true,
            },
        ),
        (
            "macos",
            Inbounds::Tun {
                os: Os::Macos,
                ipv6: true,
            },
        ),
    ]
    .map(|(name, inbounds)| (name, desktop_config(shared.clone(), "/geo".as_ref(), inbounds)))
    .to_vec();
    let held = blackhole_config(&made[2].1);
    made.push(("blocked", held));
    for (name, made) in made {
        let file = format!("{}/../fixtures/desktop-{name}.json", env!("CARGO_MANIFEST_DIR"));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::write(&file, serde_json::to_string_pretty(&made).unwrap() + "\n").unwrap();
        }
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            made, saved,
            "{name}: run with UPDATE_FIXTURES=1 after a deliberate change"
        );
    }
}

#[test]
fn only_a_refused_prompt_counts_as_declined() {
    for (windows, code, declined) in [
        (false, 126, true),
        (false, 127, true),
        (false, 1, false),
        (true, 126, false),
    ] {
        assert_eq!(
            exit_error(windows, code).code == DECLINED,
            declined,
            "windows {windows} code {code}"
        );
    }
}

#[test]
fn reads_the_time_from_every_ping() {
    let cp866 = b"\x8E\xE2\xA2\xA5\xE2 1.1.1.1: \xE7\xA8\xE1\xAB\xAE \xA1\xA0\xA9\xE2=32 \xA2\xE0\xA5\xAC\xEF=23\xAC\xE1 TTL=57\r\n\xA2\xE0\xA5\xAC\xEF=19\xAC\xE1 TTL=57";
    assert_eq!(best_time(cp866), Some(19));
    assert_eq!(
        best_time("64 bytes: icmp_seq=1 ttl=57 время=23,6 мс".as_bytes()),
        Some(24)
    );
    assert_eq!(
        best_time(b"64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=12.4 ms"),
        Some(12)
    );
    assert_eq!(best_time(b"Reply from 127.0.0.1: bytes=32 time<1ms TTL=128"), Some(1));
    assert_eq!(best_time(b"Request timed out. bytes=32 TTL=57"), None);
}

#[tokio::test]
async fn measures_servers_that_answer_and_marks_the_rest() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let open = listener.local_addr().unwrap().port();
    let at = |host: &str, port| {
        Some(Endpoint {
            host: host.into(),
            port,
            udp: false,
        })
    };
    let limit = Duration::from_millis(1500);
    let delays = measure(
        vec![
            at("127.0.0.1", 1),
            None,
            at("127.0.0.1", open),
            at("no-such-host.invalid", 443),
        ],
        limit,
    )
    .await;
    assert_eq!((delays[0], delays[1], delays[3]), (-1, -1, -1));
    assert!((0..500).contains(&delays[2]), "{delays:?}");
}
