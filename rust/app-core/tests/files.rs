//! Rule files and app updates.
mod common;

use std::cmp::Ordering;
use std::path::PathBuf;

use app_core::geo::{Dataset, Readiness, Sources, dataset, readiness, update, updated_at};
use app_core::model::Settings;
use app_core::net::{client, download, download_unless_stalled};
use app_core::updater::{Update, check, compare_versions};
use app_core::{now_ms, state::Store};
use common::{Files, Reply, TestServer, files, reply, store_in};
use serde_json::{Value, json};

fn settings(v: Value) -> Settings {
    serde_json::from_value(v).unwrap()
}

fn presets() -> Settings {
    settings(json!({"ruDirect": true, "blockAds": true}))
}

fn rare() -> Settings {
    settings(json!({"customRules": {"proxy": ["geosite:ru-blocked-all"]}}))
}

#[test]
fn common_categories_need_only_the_small_set() {
    let rules = |list: &[&str]| settings(json!({"customRules": {"proxy": list}}));
    assert_eq!(dataset(&presets()), Dataset::Lite);
    assert_eq!(
        dataset(&rules(&["geosite:YouTube", "geoip:telegram", "example.com"])),
        Dataset::Lite
    );
    assert_eq!(dataset(&rare()), Dataset::Full);
    assert_eq!(dataset(&rules(&[" EXT:my.dat:x"])), Dataset::Full);
}

struct Geo {
    server: TestServer,
    files: Files,
    store: Store,
    dir: PathBuf,
    sources: Sources,
}

async fn geo() -> Geo {
    let (server, files) = (TestServer::start().await, files());
    let at = |path: &str| format!("{}/{path}", server.base);
    let sources = Sources {
        lite: vec![at("lite1"), at("lite2")],
        full: vec![at("full1"), at("full2")],
    };
    Geo {
        store: store_in(&files),
        dir: files.dir.path().join("geo"),
        files,
        sources,
        server,
    }
}

impl Geo {
    async fn update(&self, settings: &Settings) -> Result<i64, app_core::error::AppError> {
        update(&self.store, &client("1").unwrap(), &self.dir, &self.sources, settings).await
    }

    fn ready(&self, settings: &Settings, later_ms: i64) -> Readiness {
        readiness(&self.store, &self.dir, &self.sources, settings, now_ms() + later_ms)
    }
}

#[tokio::test]
async fn the_small_set_is_tried_first_and_the_full_one_backs_it_up() {
    let g = geo().await;
    assert_eq!(g.ready(&presets(), 0), Readiness::Missing);
    for answer in [
        reply(504, ""),
        reply(200, "ip"),
        reply(404, ""),
        reply(200, "ip"),
        reply(200, "site"),
    ] {
        g.server.push(answer);
    }
    assert!(g.update(&presets()).await.unwrap() > 0);
    let want = [
        "lite1/geoip.dat",
        "lite2/geoip.dat",
        "lite2/geosite.dat",
        "full1/geoip.dat",
        "full1/geosite.dat",
    ];
    assert_eq!(g.server.lines(), want.map(|p| format!("GET /{p}")));
    assert_eq!(std::fs::read_to_string(g.dir.join("geosite.dat")).unwrap(), "site");
    assert_eq!(g.ready(&rare(), 0), Readiness::Ready, "the full set serves every rule");
    drop(g.files);
}

#[tokio::test]
async fn small_files_do_not_serve_a_rule_that_needs_the_full_set() {
    let g = geo().await;
    g.server.push(reply(200, "ip"));
    g.server.push(reply(200, "site"));
    g.update(&presets()).await.unwrap();
    assert_eq!(g.ready(&presets(), 0), Readiness::Ready);
    assert_eq!(g.ready(&rare(), 0), Readiness::Missing);
    let week = 7 * 24 * 3_600_000;
    assert_eq!(g.ready(&presets(), week - 60_000), Readiness::Ready);
    assert_eq!(g.ready(&presets(), week + 60_000), Readiness::Stale);
}

#[tokio::test]
async fn files_from_an_unknown_source_do_not_count_and_no_rule_needs_none() {
    let g = geo().await;
    std::fs::create_dir_all(&g.dir).unwrap();
    for name in ["geoip.dat", "geosite.dat"] {
        std::fs::write(g.dir.join(name), "x").unwrap();
    }
    g.store
        .set_item("geo.source", Some(r#"{"geosite.dat":"https://old.example/dlc.dat"}"#))
        .unwrap();
    assert_eq!(g.ready(&presets(), 0), Readiness::Missing);
    assert_eq!(g.ready(&Settings::default(), 0), Readiness::Ready);
    let released = r#"{"geosite.dat":"https://cdn.jsdelivr.net/gh/WeIbSchatten/We1ssConnect@geo/geosite.dat"}"#;
    g.store.set_item("geo.source", Some(released)).unwrap();
    assert_eq!(
        g.ready(&presets(), 0),
        Readiness::Ready,
        "files an earlier version downloaded still serve"
    );
    std::fs::write(g.dir.join("geoip.dat"), "").unwrap();
    assert_eq!((updated_at(&g.dir), g.ready(&presets(), 0)), (0, Readiness::Missing));
}

#[tokio::test]
async fn a_failed_download_keeps_the_old_file() {
    let (server, f) = (TestServer::start().await, files());
    let (http, target) = (client("1").unwrap(), f.dir.path().join("geoip.dat"));
    std::fs::write(&target, "old").unwrap();
    for answer in [reply(404, "missing"), reply(200, "")] {
        server.push(answer);
        assert!(download(&http, &server.base, &target, |_, _| {}).await.is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    }
    assert!(!target.with_added_extension("part").exists());
    let mut seen = Vec::new();
    server.push(reply(200, "fresh"));
    download(&http, &server.base, &target, |done, total| seen.push((done, total)))
        .await
        .unwrap();
    assert_eq!(
        (std::fs::read_to_string(&target).unwrap().as_str(), seen),
        ("fresh", vec![(5, 5)])
    );
}

/// Throttled networks let a connection open and then pass nothing.
#[tokio::test]
async fn a_stalled_download_ends() {
    let (server, f) = (TestServer::start().await, files());
    let (hold, gate) = tokio::sync::oneshot::channel();
    server.push(Reply {
        gate: Some(gate),
        ..reply(200, "late")
    });
    let (http, target) = (client("1").unwrap(), f.dir.path().join("geoip.dat"));
    let limit = std::time::Duration::from_millis(50);
    let err = download_unless_stalled(&http, &server.base, &target, limit, |_, _| {})
        .await
        .unwrap_err();
    assert_eq!(err.message, "the download stalled");
    drop(hold);
}

#[test]
fn compares_dotted_versions() {
    for (a, b, want) in [
        ("1.0.1", "1.0.0", Ordering::Greater),
        ("v1.0.0", "1.0.0", Ordering::Equal),
        ("0.9.12", "1.0.0", Ordering::Less),
        ("1.10.0", "1.9.9", Ordering::Greater),
        ("1.2", "1.2.0", Ordering::Equal),
    ] {
        assert_eq!(compare_versions(a, b), want, "{a} {b}");
    }
}

#[tokio::test]
async fn an_update_is_offered_only_with_a_file_for_this_build() {
    let server = TestServer::start().await;
    let release = json!({
        "tag_name": "v1.13.0", "body": "notes", "html_url": "page",
        "assets": [
            {"name": "we1ssconnect-desktop-1.13.0-linux-amd64", "browser_download_url": "l", "size": 1},
            {"name": "we1ssconnect-desktop-1.13.0-windows-amd64-setup.exe", "browser_download_url": "w", "size": 2},
        ],
    });
    let found = Update {
        version: "1.13.0".into(),
        notes: "notes".into(),
        url: "w".into(),
        size: 2,
        page: "page".into(),
    };
    for (current, asset, want) in [
        ("1.12.9", "windows-amd64-setup.exe", Some(found)),
        ("1.13.0", "windows-amd64-setup.exe", None),
        ("1.12.9", "linux-arm64", None),
    ] {
        server.push(reply(200, release.to_string()));
        assert_eq!(
            check(&client("1").unwrap(), &server.base, current, asset)
                .await
                .unwrap(),
            want,
            "{current} {asset}"
        );
    }
}
