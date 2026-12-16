//! The real helper: `go build` it first and name it in WE1SSCONNECT_CORE.

use std::time::Duration;

use app_core::app::Tools;
use app_core::config::server_endpoint;
use app_core::subscription::ShareLinks;
use engine::process::LocalHelper;
use engine::session::Engine;
use serde_json::json;

fn program() -> Option<String> {
    let program = std::env::var("WE1SSCONNECT_CORE").ok();
    assert!(
        program.is_some() || std::env::var("CI").is_err(),
        "CI must build the helper and set WE1SSCONNECT_CORE"
    );
    program
}

#[tokio::test]
async fn the_real_helper_runs_xray_for_the_app() {
    let Some(program) = program() else {
        return eprintln!("skipped: WE1SSCONNECT_CORE is not set");
    };
    let local = LocalHelper::new(&program);
    let helper = local.get().await.unwrap();
    assert!(helper.proven().await);
    assert!(!helper.running().await);
    assert!(helper.version().await.unwrap().contains('.'));

    let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", site.local_addr().unwrap());
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        while let Ok((mut stream, _)) = site.accept().await {
            let _ = stream.read(&mut [0; 2048]).await;
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi")
                .await;
        }
    });
    let config = json!({
        "stats": {}, "policy": {"system": {"statsOutboundUplink": true, "statsOutboundDownlink": true}},
        "outbounds": [{"tag": "s-a", "protocol": "freedom"}, {"tag": "s-b", "protocol": "freedom"}],
        "routing": {
            "balancers": [{"tag": "main", "selector": ["s-"], "strategy": {"type": "random"}}],
            "rules": [{"type": "field", "network": "tcp,udp", "balancerTag": "main"}],
        },
    });
    helper.start(&config, "s-b").await.unwrap();
    assert!(helper.running().await);
    assert!(helper.balancer_target().await.unwrap().starts_with("s-"));
    assert_eq!(helper.http_get(&url, 5000).await.unwrap(), "hi");
    assert!(helper.delay(&url, "s-a", 5000).await.unwrap() >= 0);
    assert!(helper.traffic().await.unwrap()["down"].as_i64().unwrap() > 0);
    assert_eq!(helper.observation().await.unwrap(), json!([]));
    helper.stop().await.unwrap();
    assert!(!helper.running().await);
    assert!(
        helper.http_get(&url, 1000).await.is_err(),
        "a stopped Xray must not let requests out"
    );
    // Xray quotes the bad value in its own message.
    let key = "SECRET-that-is-no-uuid-and-longer-than-thirty-letters";
    let settings = json!({"address": "h", "port": 1, "id": key, "encryption": "none"});
    let bad = json!({"outbounds": [{"protocol": "vless", "settings": settings}]});
    assert_eq!(helper.start(&bad, "").await.unwrap_err().message, "config-rejected");
}

#[tokio::test]
async fn share_links_survive_the_round_trip() {
    let Some(program) = program() else {
        return eprintln!("skipped: WE1SSCONNECT_CORE is not set");
    };
    let local = LocalHelper::new(&program);
    let helper = local.get().await.unwrap();
    let links = "trojan://pw@h.example:443?security=tls&sni=h.example&type=tcp#Finland\n\
                 vless://11111111-2222-4333-8444-000000000001@[2001:db8::1]:8443?encryption=none&security=tls&type=tcp#Six";
    let refused = helper.convert("vless://SECRET@").await.unwrap_err();
    assert!(
        refused.code == "no_servers" && !refused.message.contains("SECRET"),
        "{refused:?}"
    );
    let json = helper.convert(links).await.unwrap();
    let names: Vec<_> = json["outbounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["tag"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Finland", "Six"]);
    let six = server_endpoint(&json["outbounds"][1]).unwrap();
    assert_eq!(
        (six.host.as_str(), six.port),
        ("2001:db8::1", 8443),
        "a bracketed address cannot be dialled"
    );
    let link = helper.share_link(json["outbounds"][0].clone()).await.unwrap();
    assert!(
        link.starts_with("trojan://pw@h.example:443") && link.ends_with("#Finland"),
        "{link}"
    );
}

#[tokio::test]
async fn a_talkative_xray_log_neither_stalls_nor_ends_the_process() {
    let Some(program) = program() else {
        return eprintln!("skipped: WE1SSCONNECT_CORE is not set");
    };
    let local = LocalHelper::new(&program);
    let helper = local.get().await.unwrap();
    let config = json!({"log": {"loglevel": "debug"}, "outbounds": [{"tag": "s-a", "protocol": "freedom"}]});
    // Each start logs several lines; together they are far more than a pipe holds.
    for _ in 0..400 {
        helper.start(&config, "").await.unwrap();
    }
    assert!(helper.running().await);
}

#[tokio::test]
async fn a_killed_helper_is_started_again() {
    let Some(program) = program() else {
        return eprintln!("skipped: WE1SSCONNECT_CORE is not set");
    };
    let local = LocalHelper::new(&program);
    let first = local.get().await.unwrap();
    local.kill().await;
    assert!(!first.running().await);
    let second = local.get().await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(5), second.proven())
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_missing_helper_is_an_error_not_a_hang() {
    let err = LocalHelper::new("no-such-program").get().await.err().unwrap();
    assert!(err.message.contains("did not start"), "{err}");
}
