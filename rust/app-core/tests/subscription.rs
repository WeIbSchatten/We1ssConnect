mod common;

use app_core::model::UserInfo;
use app_core::net::client;
use app_core::now_ms;
use app_core::subscription::*;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use common::{FakeLinks, TestServer, files, reply, store_in};

const SUB: &str = "vless://a@h:443#Finland\ntrojan://p@h:443#Netherlands";

#[test]
fn reads_subscription_userinfo() {
    let info = UserInfo {
        upload: 10,
        download: 20,
        total: 1000,
        expire: 1_790_000_000,
    };
    assert_eq!(
        parse_user_info(Some("upload=10; download=20; total=1000; expire=1790000000")),
        Some(info)
    );
    assert_eq!(
        parse_user_info(Some("Total=5;junk;expire=x")),
        Some(UserInfo {
            total: 5,
            ..UserInfo::default()
        })
    );
    assert_eq!(parse_user_info(Some("garbage")), None);
    assert_eq!(parse_user_info(None), None);
}

#[test]
fn reads_a_plain_or_base64_title() {
    assert_eq!(parse_title(Some("My VPN")).as_deref(), Some("My VPN"));
    assert_eq!(parse_title(Some("base64:0JzQvtC5IFZQTg==")).as_deref(), Some("Мой VPN"));
    assert_eq!(parse_title(Some("base64:%%%")), None);
    assert_eq!(parse_title(Some("Мой VPN")).as_deref(), Some("Мой VPN"));
    assert_eq!(parse_title(Some("  ")), None);
}

#[test]
fn finds_telegram_proxies_in_plain_and_base64_bodies() {
    let mtproto = "tg://proxy?server=mt.example.com&port=8443&secret=ee00";
    let web = "https://t.me/webproxy?server=proxy.example.com&secret=abc";
    let body = format!("vless://id@1.2.3.4:443#a\r\n{mtproto}\r\n\r\n{web}\r\n{mtproto}\r\nhttps://t.me/channel");
    for text in [body.clone(), STANDARD.encode(&body), URL_SAFE_NO_PAD.encode(&body)] {
        assert_eq!(telegram_links(&text), [mtproto, web]);
    }
    assert!(telegram_links("not base64 either!").is_empty());
}

#[tokio::test]
async fn adds_a_subscription_and_refreshes_it_keeping_ids_and_name() {
    let (server, f) = (TestServer::start().await, files());
    let (store, http) = (store_in(&f), client("1.2.3").unwrap());
    let url = format!("{}/sub/abc", server.base);
    server.push(
        reply(200, SUB)
            .header("profile-title", "Panel")
            .header("subscription-userinfo", "total=7"),
    );
    assert_eq!(
        add_from_text(&store, &http, &FakeLinks, &format!(" {url} "), None, "Keys 1").await,
        Ok(2)
    );

    let first = store.get().profiles[0].clone();
    assert_eq!(
        (first.name.as_str(), first.url.as_deref()),
        ("Panel", Some(url.as_str()))
    );
    assert_eq!(first.user_info.unwrap().total, 7);
    let asked = &server.asked()[0];
    assert_eq!(asked.header("user-agent"), Some("We1ssConnect/1.2.3"));
    assert_eq!(
        (asked.header("authorization"), asked.header("x-we1ssconnect-features")),
        (None, None)
    );

    server.push(reply(200, "trojan://p@h:443#Netherlands\nvless://c@h:443#Sweden").header("profile-title", "Renamed"));
    refresh(&store, &http, &FakeLinks, &first.id).await.unwrap();
    let after = store.get().profiles[0].clone();
    assert_eq!((after.id.as_str(), after.name.as_str()), (first.id.as_str(), "Panel"));
    assert_eq!(after.servers[0].id, first.servers[1].id, "Netherlands keeps its id");
    assert!(
        first.servers.iter().all(|s| s.id != after.servers[1].id),
        "Sweden is new"
    );
}

#[tokio::test]
async fn servers_with_the_same_name_keep_separate_ids() {
    let (server, f) = (TestServer::start().await, files());
    let (store, http) = (store_in(&f), client("1").unwrap());
    let body = "vless://a@h:1#Same\nvless://b@h:2#Same\nvless://c@h:3";
    server.push(reply(200, body));
    add_from_text(&store, &http, &FakeLinks, &server.base, None, "")
        .await
        .unwrap();
    let before: Vec<_> = store.get().servers().into_iter().map(|s| (s.id, s.name)).collect();
    assert_eq!(before[2].1, "vless 3");
    assert_ne!(before[0].0, before[1].0);
    server.push(reply(200, body));
    refresh(&store, &http, &FakeLinks, &store.get().profiles[0].id)
        .await
        .unwrap();
    assert_eq!(
        store
            .get()
            .servers()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect::<Vec<_>>(),
        before
    );
}

#[tokio::test]
async fn adds_share_links_as_a_named_group() {
    let f = files();
    let (store, http) = (store_in(&f), client("1").unwrap());
    assert_eq!(
        add_from_text(&store, &http, &FakeLinks, SUB, Some("  "), "Keys 1").await,
        Ok(2)
    );
    assert_eq!(
        add_from_text(&store, &http, &FakeLinks, "vless://x@y:1#z", Some(" Mine "), "Keys 2").await,
        Ok(1)
    );
    let names: Vec<_> = store
        .get()
        .profiles
        .iter()
        .map(|p| (p.name.clone(), p.url.clone()))
        .collect();
    assert_eq!(names, [("Keys 1".to_string(), None), ("Mine".to_string(), None)]);
    for (text, code) in [("  ", "empty"), ("hello", "no_servers")] {
        assert_eq!(
            add_from_text(&store, &http, &FakeLinks, text, None, "")
                .await
                .unwrap_err()
                .code,
            code
        );
    }
}

#[tokio::test]
async fn a_failed_request_never_names_the_secret_address() {
    let f = files();
    let (store, http) = (store_in(&f), client("1").unwrap());
    // Nothing listens on port 1.
    let err = add_from_text(&store, &http, &FakeLinks, "http://127.0.0.1:1/sub/SECRET-ID", None, "")
        .await
        .unwrap_err();
    assert_eq!(err.code, "network");
    assert!(
        !err.message.contains("SECRET-ID") && !err.message.is_empty(),
        "{}",
        err.message
    );
}

#[tokio::test]
async fn refreshing_all_reports_the_failed_one_and_updates_the_rest() {
    let (server, f) = (TestServer::start().await, files());
    let (store, http) = (store_in(&f), client("1").unwrap());
    for path in ["one", "two"] {
        server.push(reply(200, SUB).header("profile-title", path));
        add_from_text(&store, &http, &FakeLinks, &format!("{}/{path}", server.base), None, "")
            .await
            .unwrap();
    }
    server.push(reply(502, "bad gateway"));
    server.push(reply(200, "vless://n@h:1#New"));
    let failures = refresh_all(&store, &http, &FakeLinks).await;
    assert_eq!(
        failures
            .iter()
            .map(|f| (f.name.as_str(), f.error.message.as_str()))
            .collect::<Vec<_>>(),
        [("one", "HTTP 502")]
    );
    let state = store.get();
    assert_eq!(
        (
            state.profiles[0].servers.len(),
            state.profiles[1].servers[0].name.as_str()
        ),
        (2, "New")
    );
}

#[tokio::test]
async fn only_subscriptions_older_than_twelve_hours_are_refreshed_quietly() {
    let (server, f) = (TestServer::start().await, files());
    let (store, http) = (store_in(&f), client("1").unwrap());
    server.push(reply(200, SUB));
    add_from_text(&store, &http, &FakeLinks, &server.base, None, "")
        .await
        .unwrap();
    refresh_stale(&store, &http, &FakeLinks, now_ms() + 11 * 3_600_000).await;
    assert_eq!(server.asked().len(), 1);
    server.push(reply(200, SUB));
    refresh_stale(&store, &http, &FakeLinks, now_ms() + 13 * 3_600_000).await;
    assert_eq!(server.asked().len(), 2);
}
