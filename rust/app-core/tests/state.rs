mod common;

use app_core::config::build_vpn_config;
use app_core::model::{AUTO_ID, Account, DesktopMode, Profile, Server};
use app_core::state::{Selection, State, Store, new_id};
use common::files;
use serde_json::{Value, json};

fn server(id: &str, ping: Option<i64>) -> Server {
    let outbound = json!({"protocol": "vless", "settings": {"address": format!("{id}.example"), "port": 443}});
    Server {
        id: id.into(),
        name: format!("Name {id}"),
        outbound,
        ping,
    }
}

fn profile(id: &str, servers: Vec<Server>) -> Profile {
    Profile {
        id: id.into(),
        name: id.into(),
        url: Some(format!("https://panel.example/{id}")),
        servers,
        ..Profile::default()
    }
}

fn restricted(id: &str, servers: Vec<Server>) -> Profile {
    let account = Account {
        base: "https://panel.example".into(),
        login: "ivanov".into(),
        token: "device-token".into(),
        expired: false,
    };
    Profile {
        restricted: true,
        account: Some(account),
        telegram: vec!["tg://proxy?server=x".into()],
        ..profile(id, servers)
    }
}

fn saved(path: &std::path::Path) -> (Value, Value) {
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let state = serde_json::from_str(file["state.v1"].as_str().unwrap()).unwrap();
    (file, state)
}

/// What We1ssConnect 1.11.5 wrote, plus fields this version does not know.
fn released_file() -> Value {
    let state = json!({
        "profiles": [{
            "id": "p1", "name": "Work", "url": "https://panel.example/sub/abc", "updatedAt": 1765000000000_i64,
            "userInfo": {"upload": 1, "download": 2, "total": 3, "expire": 0},
            "servers": [{"id": "s1", "name": "Finland", "ping": 42, "outbound": {"protocol": "vless", "extra": {"deep": [1, 2]}}}],
            "telegram": ["tg://proxy?server=a"],
            "account": {"base": "https://panel.example", "login": "a.smirnova", "token": "t1"},
            "fromTheFuture": {"x": 1},
        }],
        "selectedId": "s1",
        "settings": {"ruDirect": true, "theme": "amoled", "dns": "quad9", "newSetting": "kept"},
    });
    json!({"state.v1": state.to_string(), "geo.source": "{}", "native.systemProxy": "1"})
}

#[test]
fn the_first_start_speaks_the_devices_language() {
    for (device, language) in [
        ("ru", "ru"),
        ("ru-RU", "ru"),
        ("RU_ru.UTF-8", "ru"),
        ("en-US", "en"),
        ("de-DE", "en"),
        ("run", "en"),
    ] {
        let f = files();
        let store = Store::open(&f.path).unwrap();
        store.start_in(device);
        assert_eq!(store.get().settings.language, language, "{device}");
        store.update(|s| s.settings.mux = true).unwrap();
        // Another phone language later changes nothing.
        let again = Store::open(&f.path).unwrap();
        again.start_in(if language == "ru" { "en" } else { "ru" });
        assert_eq!(again.get().settings.language, language, "{device}");
    }
}

#[test]
fn an_update_keeps_the_language_of_a_released_version() {
    let f = files();
    std::fs::write(&f.path, released_file().to_string()).unwrap();
    let store = Store::open(&f.path).unwrap();
    store.start_in("en-US");
    assert_eq!(store.get().settings.language, "ru");
}

#[test]
fn a_released_version_file_survives_open_and_save() {
    let f = files();
    std::fs::write(&f.path, released_file().to_string()).unwrap();
    let store = Store::open(&f.path).unwrap();
    let state = store.get();
    assert_eq!(state.selection(), Selection::Pinned(&state.profiles[0].servers[0]));
    assert!(state.settings.ru_direct && state.settings.bypass_lan && !state.settings.kill_switch);
    assert_eq!(state.settings.desktop_mode, DesktopMode::Proxy);

    store.update(|s| s.settings.ipv6 = true).unwrap();
    let (file, after) = saved(&f.path);
    let before: Value = serde_json::from_str(released_file()["state.v1"].as_str().unwrap()).unwrap();
    assert_eq!(after["profiles"], before["profiles"]);
    assert_eq!(after["selectedId"], "s1");
    for (key, value) in before["settings"].as_object().unwrap() {
        assert_eq!(&after["settings"][key], value, "setting {key}");
    }
    assert_eq!(after["settings"]["ipv6"], true);
    assert_eq!(
        (&file["geo.source"], &file["native.systemProxy"]),
        (&json!("{}"), &json!("1"))
    );
    assert!(!f.path.with_added_extension("broken").exists());
}

#[test]
fn a_broken_file_is_set_aside_not_lost() {
    let f = files();
    std::fs::write(&f.path, "{\"state.v1\": \"{tru").unwrap();
    let store = Store::open(&f.path).unwrap();
    assert_eq!(store.get(), State::default());
    store
        .update(|s| s.upsert(profile("new", vec![server("a", None)])))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(f.path.with_added_extension("broken")).unwrap(),
        "{\"state.v1\": \"{tru"
    );
    assert_eq!(saved(&f.path).1["profiles"][0]["id"], "new");
}

#[test]
fn one_unreadable_part_does_not_reset_the_rest() {
    let f = files();
    let state = json!({
        "profiles": [{"name": "no id"}, {"id": "ok", "name": "ok", "updatedAt": 1.0, "servers": []}],
        "selectedId": null, "settings": {"dns": "unknown-resolver", "mux": true},
    });
    std::fs::write(&f.path, json!({"state.v1": state.to_string()}).to_string()).unwrap();
    let state = Store::open(&f.path).unwrap().get();
    assert_eq!(state.profiles.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["ok"]);
    assert!(state.settings.mux);
    assert!(f.path.with_added_extension("broken").exists());
}

#[test]
fn one_unreadable_field_or_server_does_not_cost_the_login() {
    let f = files();
    let good = json!({"id": "s1", "name": "Finland", "outbound": {"protocol": "vless"}});
    let profile = json!({
        "id": "p", "name": "Work", "url": "https://panel.example/portal/api/sub", "updatedAt": 5, "telegram": null,
        "servers": [good, {"name": "no id"}], "account": {"base": "https://panel.example", "login": "a", "token": "t1"},
    });
    let state = json!({"profiles": [profile], "selectedId": "s1", "settings": {}});
    std::fs::write(&f.path, json!({"state.v1": state.to_string()}).to_string()).unwrap();
    let state = Store::open(&f.path).unwrap().get();
    let kept = &state.profiles[0];
    assert_eq!(
        (kept.account.as_ref().unwrap().token.as_str(), kept.updated_at),
        ("t1", 5)
    );
    assert_eq!(kept.servers.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s1"]);
    assert!(f.path.with_added_extension("broken").exists());
}

#[test]
fn a_failed_save_keeps_the_old_state_and_file() {
    let f = files();
    let store = Store::open(&f.path).unwrap();
    store.update(|s| s.settings.mux = true).unwrap();
    let before = std::fs::read(&f.path).unwrap();
    // A directory in the way of the temporary file makes the write fail.
    std::fs::create_dir(f.path.with_added_extension("tmp")).unwrap();
    let changes = store.subscribe();
    assert_eq!(store.update(|s| s.settings.mux = false).unwrap_err().code, "io");
    assert!(store.get().settings.mux);
    assert_eq!(std::fs::read(&f.path).unwrap(), before);
    assert!(!changes.has_changed().unwrap());
}

#[test]
fn listeners_wake_only_on_a_real_change() {
    let f = files();
    let store = Store::open(&f.path).unwrap();
    let changes = store.subscribe();
    store.update(|s| s.settings.mux = false).unwrap();
    assert!(!changes.has_changed().unwrap());
    store.update(|s| s.settings.mux = true).unwrap();
    assert!(changes.has_changed().unwrap());
}

#[test]
fn the_window_sees_nothing_of_a_restricted_profile() {
    let mut state = State::default();
    state.upsert(restricted("corp", vec![server("hidden", Some(5))]));
    let view = state.view();
    let text = view.to_string();
    for secret in ["hidden", "device-token", "/corp\"", "tg://", "Name "] {
        assert!(!text.contains(secret), "the view reveals {secret}: {text}");
    }
    let shown = &view["profiles"][0];
    assert_eq!(
        (&shown["restricted"], &shown["connectable"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        shown["account"],
        json!({"base": "https://panel.example", "login": "ivanov", "expired": false})
    );
    assert_eq!(view["selectedId"], AUTO_ID);

    let config = build_vpn_config(&state.servers(), state.fastest().unwrap(), &state.settings, true);
    assert_eq!(
        config["outbounds"][0]["tag"], "s-hidden",
        "the tunnel still uses the servers"
    );
}

#[test]
fn an_ordinary_profile_shows_its_servers_but_not_its_token() {
    let mut state = State::default();
    state.upsert(Profile {
        restricted: false,
        ..restricted("home", vec![server("a", None)])
    });
    let view = state.view();
    assert_eq!(view["profiles"][0]["servers"][0]["id"], "a");
    assert_eq!(view["profiles"][0]["url"], "https://panel.example/home");
    assert!(!view.to_string().contains("device-token"));
}

#[test]
fn a_restricted_server_cannot_be_pinned() {
    let mut state = State::default();
    state.upsert(profile("home", vec![server("a", None)]));
    state.upsert(restricted("corp", vec![server("hidden", None)]));
    state.selected_id = Some("hidden".into());
    assert_eq!(state.selection(), Selection::Auto);
    state.remove_server("hidden");
    assert_eq!(state.servers().len(), 2, "nor can it be removed one by one");

    // The policy was lifted: the same choice works again.
    state.profiles[1].restricted = false;
    assert!(matches!(state.selection(), Selection::Pinned(s) if s.id == "hidden"));
}

#[test]
fn selection_falls_back_to_the_first_visible_server() {
    let mut state = State::default();
    assert_eq!(
        (state.selection(), state.view()["selectedId"].clone()),
        (Selection::Auto, Value::Null)
    );
    state.upsert(restricted("corp", vec![server("hidden", None)]));
    state.upsert(profile("home", vec![server("a", None), server("b", None)]));
    state.selected_id = Some("gone".into());
    assert!(matches!(state.selection(), Selection::Pinned(s) if s.id == "a"));
}

#[test]
fn the_fastest_server_answers_and_has_the_lowest_delay() {
    let mut state = State::default();
    state.upsert(profile(
        "p",
        vec![
            server("dead", Some(-1)),
            server("slow", Some(90)),
            server("fast", Some(12)),
            server("new", None),
        ],
    ));
    assert_eq!(state.fastest().unwrap().id, "fast");
    state.set_pings(&[("fast".to_string(), -1), ("slow".to_string(), -1)].into());
    assert_eq!(state.fastest().unwrap().id, "dead");
}

#[test]
fn the_last_key_of_a_group_takes_the_group_with_it() {
    let mut state = State::default();
    state.upsert(Profile {
        url: None,
        ..profile("keys", vec![server("k", None)])
    });
    state.upsert(profile("sub", vec![server("s", None)]));
    state.remove_server("k");
    state.remove_server("s");
    assert_eq!(
        state.profiles.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["sub"]
    );
}

#[test]
fn ids_made_in_the_same_moment_differ() {
    let ids: std::collections::HashSet<_> = (0..1000).map(|_| new_id()).collect();
    assert_eq!(ids.len(), 1000);
}
