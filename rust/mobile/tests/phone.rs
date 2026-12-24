//! The phone's side of the app against a Kotlin side that only remembers what it was asked.

#[path = "../../app-core/tests/common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app_core::error::Result;
use app_core::geo::Sources;
use app_core::state::Store;
use common::{TestServer, reply};
use serde_json::{Value, json};
use we1ssconnect::phone::{Native, Phone};
use we1ssconnect::start::{App, open};

#[derive(Default)]
struct Fake {
    answers: Mutex<HashMap<&'static str, Value>>,
    asked: Mutex<Vec<(String, Value)>>,
    events: Mutex<Vec<(String, Value)>>,
}

impl Fake {
    fn answer(&self, question: &'static str, answer: Value) {
        self.answers.lock().unwrap().insert(question, answer);
    }

    fn asked(&self, question: &str) -> Vec<Value> {
        let asked = self.asked.lock().unwrap();
        let args = asked.iter().filter(|(q, _)| q == question);
        args.map(|(_, args)| args.clone()).collect()
    }
}

impl Native for Fake {
    fn ask(&self, question: &str, args: &str) -> Result<String> {
        let args = serde_json::from_str(args).unwrap();
        self.asked.lock().unwrap().push((question.into(), args));
        let answer = self.answers.lock().unwrap().get(question).cloned();
        Ok(answer.unwrap_or(json!({"ok": null})).to_string())
    }

    fn event(&self, name: &str, data: &str) {
        let data = serde_json::from_str(data).unwrap();
        self.events.lock().unwrap().push((name.into(), data));
    }
}

/// What 1.11.5 wrote into the preferences.
fn old_state() -> String {
    let outbound = json!({"protocol": "vless", "settings": {"address": "h.example", "port": 443}});
    let server = |id: &str, name: &str| json!({"id": id, "name": name, "outbound": outbound, "ping": 40});
    json!({
        "profiles": [{
            "id": "p1", "name": "a.smirnova @ vpn.example.com", "url": "https://vpn.example.com/portal/api/sub",
            "updatedAt": 1_765_000_000_000_i64, "servers": [server("f", "🇫🇮 Финляндия"), server("n", "Netherlands")],
            "account": {"base": "https://vpn.example.com", "login": "a.smirnova", "token": "t1"},
        }],
        "selectedId": "n",
        "settings": {"appMode": "include", "apps": ["org.telegram.messenger"], "killSwitch": true, "language": "en"},
    })
    .to_string()
}

async fn start(fake: &Arc<Fake>, dir: &Path) -> Arc<App> {
    let setup = json!({
        "data": dir.join("data"), "geo": dir.join("geo"), "version": "1.13.0",
        "device": {"name": "Pixel 8", "abi": "arm64-v8a", "updates": dir.join("updates"), "language": "en-GB"},
    });
    open(fake.clone(), serde_json::from_value(setup).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn takes_the_data_of_the_old_version_over_once() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer(
        "old_data",
        json!({"ok": {"state.v1": old_state(), "native.language": "en"}}),
    );
    let app = start(&fake, dir.path()).await;
    let state = app.store.get();
    assert_eq!(state.profiles[0].account.as_ref().unwrap().token, "t1");
    assert_eq!(state.profiles[0].servers[0].name, "🇫🇮 Финляндия");
    assert_eq!(state.selected_id.as_deref(), Some("n"));
    assert_eq!(state.settings.apps, ["org.telegram.messenger"]);
    assert_eq!(fake.asked("forget_old_data").len(), 1);

    app.call("remove_server", json!({"id": "n"})).await.unwrap();
    let again = start(&fake, dir.path()).await;
    assert_eq!(again.store.get().profiles[0].servers.len(), 1, "the old data came back");
    assert_eq!(fake.asked("old_data").len(), 1);
}

#[tokio::test]
async fn a_new_phone_starts_in_its_own_language() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    let app = start(&fake, dir.path()).await;
    assert_eq!(app.store.get().view()["settings"]["language"], "en");
}

#[tokio::test]
async fn old_data_is_not_forgotten_before_it_is_saved() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer("old_data", json!({"ok": {"state.v1": old_state()}}));
    std::fs::write(dir.path().join("data"), "a file where the folder should be").unwrap();
    let setup = json!({
        "data": dir.path().join("data"), "geo": dir.path().join("geo"), "version": "1.13.0",
        "device": {"name": "Pixel 8", "abi": "arm64-v8a", "updates": dir.path().join("updates")},
    });
    assert!(
        open(fake.clone(), serde_json::from_value(setup).unwrap())
            .await
            .is_err()
    );
    assert!(fake.asked("forget_old_data").is_empty());
}

#[tokio::test]
async fn connects_the_service_with_the_users_choice() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer("old_data", json!({"ok": {"state.v1": old_state()}}));
    fake.answer("allow_vpn", json!({"ok": true}));
    let app = start(&fake, dir.path()).await;
    assert_eq!(app.call("connect", Value::Null).await.unwrap(), true);
    let request = fake.asked("start").pop().unwrap();
    assert_eq!(request["title"], "Netherlands");
    assert_eq!(request["target"], "s-n");
    assert_eq!(request["appMode"], "include");
    assert_eq!(request["apps"], json!(["org.telegram.messenger"]));
    assert_eq!(request["killSwitch"], true);
    let config: Value = serde_json::from_str(request["config"].as_str().unwrap()).unwrap();
    assert_eq!(config["inbounds"][0]["protocol"], "tun");

    app.call("select_server", json!({"id": "auto"})).await.unwrap();
    app.call("connect", Value::Null).await.unwrap();
    assert_eq!(fake.asked("start").pop().unwrap()["title"], "Auto (fastest)");
}

#[tokio::test]
async fn a_refused_vpn_permission_starts_nothing() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer("old_data", json!({"ok": {"state.v1": old_state()}}));
    fake.answer("allow_vpn", json!({"ok": false}));
    let app = start(&fake, dir.path()).await;
    assert_eq!(app.call("connect", Value::Null).await.unwrap_err().code, "vpn_denied");
    assert!(fake.asked("start").is_empty());
}

#[tokio::test]
async fn tells_what_the_service_does_and_what_kotlin_refused() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer(
        "status",
        json!({"ok": {"state": "blocked", "error": "server unreachable"}}),
    );
    let app = start(&fake, dir.path()).await;
    let shown = app.call("snapshot", Value::Null).await.unwrap();
    assert_eq!(
        shown["status"],
        json!({"state": "blocked", "error": "server unreachable"})
    );
    assert_eq!(shown["platform"], "arm64-v8a.apk");

    fake.answer(
        "convert",
        json!({"error": {"code": "no_servers", "message": "no servers found"}}),
    );
    let text = json!({"text": "hello", "name": null, "groupName": "Keys 1"});
    assert_eq!(app.call("add_from_text", text).await.unwrap_err().code, "no_servers");
}

/// The screens see changes as events, without tokens.
#[tokio::test]
async fn a_change_reaches_the_screens() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer("old_data", json!({"ok": {"state.v1": old_state()}}));
    let app = start(&fake, dir.path()).await;
    app.call("select_server", json!({"id": "f"})).await.unwrap();
    for _ in 0..100 {
        if !fake.events.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let events = fake.events.lock().unwrap();
    assert_eq!(
        (events[0].0.as_str(), &events[0].1["selectedId"]),
        ("state", &json!("f"))
    );
    assert!(!events[0].1.to_string().contains("\"t1\""));
}

#[tokio::test]
async fn a_switch_names_the_new_server_and_a_removed_one_is_forgotten() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    fake.answer("old_data", json!({"ok": {"state.v1": old_state()}}));
    fake.answer("status", json!({"ok": {"state": "connected", "error": null}}));
    fake.answer("set_target", json!({"ok": true}));
    let app = start(&fake, dir.path()).await;
    app.call("select_server", json!({"id": "f"})).await.unwrap();
    app.call("apply_selection", Value::Null).await.unwrap();
    assert_eq!(
        fake.asked("set_target"),
        [json!({"target": "s-f", "title": "🇫🇮 Финляндия"})]
    );
    assert!(fake.asked("forget_connection").is_empty());
    app.call("remove_server", json!({"id": "f"})).await.unwrap();
    assert_eq!(fake.asked("forget_connection").len(), 1);
}

/// A refresh in the background and one from the settings used to write over each other's file.
#[tokio::test]
async fn rule_files_are_downloaded_once_at_a_time() {
    let (fake, dir) = (Arc::new(Fake::default()), tempfile::tempdir().unwrap());
    let server = TestServer::start().await;
    for _ in 0..4 {
        server.push(reply(200, "rules"));
    }
    let device = json!({"name": "Pixel 8", "abi": "arm64-v8a", "updates": dir.path()});
    let phone = Phone::new(fake, serde_json::from_value(device).unwrap());
    let store = Arc::new(Store::open(dir.path().join("store.json")).unwrap());
    store.update(|s| s.settings.ru_direct = true).unwrap();
    let sources = Sources {
        lite: vec![server.base.clone()],
        full: Vec::new(),
    };
    let app = Arc::new(App::with_sources(phone, store, dir.path().join("geo"), "1", sources).unwrap());
    let update = || app.call("update_geo", Value::Null);
    let (first, second) = tokio::join!(update(), update());
    assert!(first.unwrap().as_i64().unwrap() > 0);
    second.unwrap();
    assert_eq!(server.lines(), ["GET /geoip.dat", "GET /geosite.dat"]);
}
