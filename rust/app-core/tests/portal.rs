mod common;

use app_core::error::AppError;
use app_core::model::{AUTO_ID, Profile};
use app_core::net::client;
use app_core::portal::*;
use app_core::state::{Selection, Store};
use app_core::subscription::refresh;
use common::{FakeLinks, Files, TestServer, files, reply, store_in};
use reqwest::Client;
use serde_json::{Value, json};
use tokio::sync::oneshot;

const SUB: &str = "vless://a@h:443#Finland\ntrojan://p@h:443#Netherlands\ntg://proxy?server=x";

struct Env {
    server: TestServer,
    files: Files,
    store: Store,
    http: Client,
}

async fn env() -> Env {
    let files = files();
    Env {
        server: TestServer::start().await,
        store: store_in(&files),
        files,
        http: client("1").unwrap(),
    }
}

impl Env {
    async fn start_login(&self, address: &str, login: &str, password: &str) -> Result<LoginStep, AppError> {
        let credentials = Credentials {
            address,
            login,
            password,
            language: "ru",
        };
        app_core::portal::login(&self.store, &self.http, &FakeLinks, credentials, "KD-WORKSTATION").await
    }

    async fn login_at(&self, address: &str, login: &str, password: &str) -> Result<Profile, AppError> {
        match self.start_login(address, login, password).await? {
            LoginStep::Done(profile) => Ok(*profile),
            LoginStep::Held(held) => panic!("held: {held:?}"),
        }
    }

    async fn hold(&self, status: u16, body: Value) -> HeldLogin {
        self.server.push(reply(status, body.to_string()));
        match self.start_login(&self.server.base, " a.smirnova ", "secret-pass").await {
            Ok(LoginStep::Held(held)) => held,
            other => panic!("not held: {other:?}"),
        }
    }

    async fn verify(&self, held: &HeldLogin, code: &str) -> Result<Profile, AppError> {
        app_core::portal::verify(&self.store, &self.http, &FakeLinks, held, code).await
    }

    async fn login(&self, token: &str) -> Profile {
        self.server.push(reply(200, json!({"token": token}).to_string()));
        self.server.push(reply(200, SUB));
        self.login_at(&self.server.base, "a.smirnova", "secret-pass")
            .await
            .unwrap()
    }

    async fn refresh(&self, id: &str) -> Result<(), AppError> {
        refresh(&self.store, &self.http, &FakeLinks, id).await
    }

    fn expired(&self) -> bool {
        self.store.get().profiles[0].account.as_ref().unwrap().expired
    }
}

#[test]
fn finds_the_server_root_in_whatever_was_typed() {
    for (input, want) in [
        ("vpn.example.com:2096", "https://vpn.example.com:2096"),
        ("https://vpn.example.com:2096/", "https://vpn.example.com:2096"),
        ("https://vpn.example.com:2096/portal", "https://vpn.example.com:2096"),
        (
            "  https://vpn.example.com:2096/portal/  ",
            "https://vpn.example.com:2096",
        ),
        ("http://10.0.0.1:2096", "http://10.0.0.1:2096"),
        ("https://vpn.example.com/vpn/portal", "https://vpn.example.com/vpn"),
        ("https://VPN.Example.com:443/", "https://vpn.example.com"),
        ("http://vpn.example.com:80/portal", "http://vpn.example.com"),
        ("[2001:db8::1]:2096", "https://[2001:db8::1]:2096"),
    ] {
        assert_eq!(portal_base(input).as_deref(), Ok(want), "{input}");
    }
    for input in ["   ", "http://", "a b"] {
        assert_eq!(portal_base(input).unwrap_err().code, "bad_address", "{input}");
    }
}

#[test]
fn device_names_fit_the_server_limit_of_64_bytes() {
    let long = "Планшет Анастасии Сергеевны для работы и поездок";
    let label = device_label(long);
    assert!(
        label.len() <= 64 && label.len() >= 63 && long.starts_with(&label),
        "{label}"
    );
    assert_eq!(device_label(" "), "We1ssConnect desktop");
}

#[tokio::test]
async fn logs_in_as_an_app_and_downloads_with_the_device_token() {
    let e = env().await;
    let profile = e.login("t1").await;
    let asked = e.server.asked();
    assert_eq!(e.server.lines(), ["POST /portal/api/login", "GET /portal/api/sub"]);
    let body: Value = serde_json::from_str(&asked[0].body).unwrap();
    assert_eq!(
        body,
        json!({"login": "a.smirnova", "password": "secret-pass", "client": "app", "device": "KD-WORKSTATION"})
    );
    assert_eq!(asked[1].header("authorization"), Some("Bearer t1"));
    assert_eq!(asked[1].header("x-we1ssconnect-features"), Some("auto-only"));

    assert_eq!(
        profile.servers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Finland", "Netherlands"]
    );
    assert_eq!(profile.telegram.len(), 1);
    assert_eq!(
        profile.name,
        format!("a.smirnova @ {}", e.server.base.trim_start_matches("http://"))
    );
    assert!(!std::fs::read_to_string(&e.files.path).unwrap().contains("secret-pass"));
}

#[tokio::test]
async fn a_refused_login_reports_the_reason_and_saves_nothing() {
    let e = env().await;
    for (status, body, code, retry) in [
        (401, r#"{"error":"invalid_credentials"}"#, "invalid_credentials", None),
        (403, r#"{"error":"must_change_password"}"#, "must_change_password", None),
        (
            403,
            r#"{"error":"two_factor_required","challenge":"c","method":"unknown"}"#,
            "two_factor_required",
            None,
        ),
        (404, "404 page not found", "portal_off", None),
        (502, "<html>", "http_502", None),
        (429, r#"{"error":"too_many_attempts"}"#, "too_many_attempts", Some(30)),
    ] {
        let mut answer = reply(status, body);
        if retry.is_some() {
            answer = answer.header("Retry-After", "30");
        }
        e.server.push(answer);
        let err = e.login_at(&e.server.base, "a", "x").await.unwrap_err();
        assert_eq!((err.code.as_str(), err.retry_after), (code, retry));
    }
    assert!(e.store.get().profiles.is_empty());
}

#[tokio::test]
async fn a_pasted_subscription_link_falls_back_to_the_server_root() {
    let e = env().await;
    e.server.push(reply(404, ""));
    e.server.push(reply(200, r#"{"token":"t1"}"#));
    e.server.push(reply(200, SUB));
    let profile = e
        .login_at(&format!("{}/sub/abc123", e.server.base), "a", "pw")
        .await
        .unwrap();
    assert_eq!(
        e.server.lines()[..2],
        ["POST /sub/abc123/portal/api/login", "POST /portal/api/login"]
    );
    assert_eq!(profile.account.unwrap().base, e.server.base);
}

#[tokio::test]
async fn logging_in_again_reuses_the_profile_and_signs_the_old_token_out() {
    let e = env().await;
    let first = e.login("t1").await;
    e.store
        .update(|s| s.selected_id = Some(first.servers[1].id.clone()))
        .unwrap();
    e.server.push(reply(200, r#"{"token":"t2"}"#));
    e.server.push(reply(200, SUB));
    e.server.push(reply(204, ""));
    let second = e
        .login_at(&format!("{}/", e.server.base), "A.Smirnova", "pw")
        .await
        .unwrap();

    assert_eq!(
        (second.id.as_str(), e.store.get().profiles.len()),
        (first.id.as_str(), 1)
    );
    let account = second.account.unwrap();
    assert_eq!((account.token.as_str(), account.login.as_str()), ("t2", "a.smirnova"));
    assert!(matches!(e.store.get().selection(), Selection::Pinned(s) if s.name == "Netherlands"));
    let last = e.server.asked().pop().unwrap();
    assert_eq!(
        (last.line.as_str(), last.header("authorization")),
        ("POST /portal/api/logout", Some("Bearer t1"))
    );
}

#[tokio::test]
async fn a_login_without_a_subscription_does_not_leave_a_device_behind() {
    let e = env().await;
    e.server.push(reply(200, r#"{"token":"t1"}"#));
    e.server.push(reply(404, r#"{"error":"no_subscription"}"#));
    e.server.push(reply(204, ""));
    assert_eq!(
        e.login_at(&e.server.base, "a", "pw").await.unwrap_err().message,
        "HTTP 404"
    );
    assert_eq!(e.server.lines()[2], "POST /portal/api/logout");
    assert!(e.store.get().profiles.is_empty());
}

#[tokio::test]
async fn only_a_revoked_token_asks_for_a_new_login_and_keeps_the_servers() {
    let e = env().await;
    let id = e.login("t1").await.id;
    e.server.push(reply(502, "bad gateway"));
    assert_eq!(e.refresh(&id).await.unwrap_err().message, "HTTP 502");
    assert!(!e.expired());
    e.server.push(reply(401, r#"{"error":"unauthorized"}"#));
    assert_eq!(e.refresh(&id).await.unwrap_err().code, "unauthorized");
    assert!(e.expired());
    assert_eq!(e.store.get().servers().len(), 2);
    e.server.push(reply(200, SUB));
    e.refresh(&id).await.unwrap();
    assert!(!e.expired(), "a working token is not expired");
}

#[tokio::test]
async fn a_late_answer_for_an_old_token_does_not_undo_a_fresh_login() {
    for (status, body) in [(401, "{}"), (200, "vless://old@h:1#Old")] {
        let e = env().await;
        let id = e.login("t1").await.id;
        let (open, gate) = oneshot::channel();
        e.server.push(common::Reply {
            gate: Some(gate),
            ..reply(status, body)
        });
        let late = async {
            let _ = e.refresh(&id).await;
        };
        let login = async {
            while e.server.asked().len() < 3 {
                tokio::task::yield_now().await;
            }
            e.server.push(reply(200, r#"{"token":"t2"}"#));
            e.server.push(reply(200, SUB));
            e.server.push(reply(204, ""));
            e.login_at(&e.server.base, "a.smirnova", "pw").await.unwrap();
            open.send(()).unwrap();
        };
        tokio::join!(late, login);
        let profile = e.store.get().profiles[0].clone();
        assert_eq!(profile.account.unwrap().token, "t2");
        assert!(!e.expired(), "after {status}");
        assert_eq!(profile.servers[0].name, "Finland", "after {status}");
    }
}

#[tokio::test]
async fn removing_an_account_signs_the_device_out_even_when_the_server_fails() {
    let e = env().await;
    let id = e.login("t1").await.id;
    e.server.push(reply(500, ""));
    remove_profile(&e.store, &e.http, &id).await.unwrap();
    let last = e.server.asked().pop().unwrap();
    assert_eq!(
        (last.line.as_str(), last.header("authorization")),
        ("POST /portal/api/logout", Some("Bearer t1"))
    );
    assert!(e.store.get().profiles.is_empty());
}

#[tokio::test]
async fn the_panel_policy_hides_the_servers_and_lifting_it_brings_them_back() {
    let e = env().await;
    e.server.push(reply(200, r#"{"token":"t1"}"#));
    e.server
        .push(reply(200, SUB).header("X-We1ssBoard-Policy", "auto-only"));
    let profile = e.login_at(&e.server.base, "ivanov", "pw").await.unwrap();
    assert!(profile.restricted && profile.telegram.is_empty());
    assert_eq!(profile.servers.len(), 2, "the tunnel needs them");
    let view = e.store.get().view();
    assert_eq!(
        (
            view["profiles"][0]["servers"].as_array().unwrap().len(),
            &view["selectedId"]
        ),
        (0, &json!(AUTO_ID))
    );
    assert!(!view.to_string().contains("Finland"));

    e.server.push(reply(200, SUB));
    e.refresh(&profile.id).await.unwrap();
    let state = e.store.get();
    assert!(!state.profiles[0].restricted);
    assert_eq!(state.view()["profiles"][0]["servers"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_panel_refusals_of_the_policy_keep_their_codes() {
    let e = env().await;
    let id = e.login("t1").await.id;
    for code in ["app_update_required", "directory_restricted"] {
        e.server.push(reply(403, json!({"error": code}).to_string()));
        assert_eq!(e.refresh(&id).await.unwrap_err().code, code);
        assert!(!e.expired());
    }
}

fn required(method: &str) -> Value {
    json!({"error": "two_factor_required", "challenge": "ch-1", "method": method, "emailHint": "i•••@corp.example"})
}

#[tokio::test]
async fn a_second_factor_holds_the_login_until_its_code() {
    let e = env().await;
    let held = e.hold(403, required("totp")).await;
    assert!(e.store.get().profiles.is_empty());
    assert_eq!((held.method.as_str(), held.login.as_str()), ("totp", "a.smirnova"));

    e.server.push(reply(400, r#"{"error":"wrong_code"}"#));
    assert_eq!(e.verify(&held, "000000").await.unwrap_err().code, "wrong_code");
    assert!(e.store.get().profiles.is_empty());

    e.server.push(reply(200, r#"{"token":"t1"}"#));
    e.server.push(reply(200, SUB));
    let profile = e.verify(&held, " 123 456 ").await.unwrap();
    assert_eq!(profile.servers.len(), 2);
    assert_eq!(e.store.get().profiles[0].account.as_ref().unwrap().token, "t1");
    let asked = e.server.asked();
    assert_eq!(
        e.server.lines(),
        [
            "POST /portal/api/login",
            "POST /portal/api/login/verify",
            "POST /portal/api/login/verify",
            "GET /portal/api/sub"
        ]
    );
    let body: Value = serde_json::from_str(&asked[2].body).unwrap();
    assert_eq!(body, json!({"challenge": "ch-1", "code": "123 456"}));
}

#[tokio::test]
async fn a_held_login_goes_on_at_the_server_that_answered() {
    let e = env().await;
    e.server.push(reply(404, ""));
    e.server.push(reply(403, required("totp").to_string()));
    let typed = format!("{}/sub/abc123", e.server.base);
    let Ok(LoginStep::Held(held)) = e.start_login(&typed, "a", "pw").await else {
        panic!("not held");
    };
    assert_eq!(held.base, e.server.base);
}

#[tokio::test]
async fn mails_the_code_again_in_the_language_of_the_app() {
    let e = env().await;
    let held = e.hold(403, required("email")).await;
    assert_eq!(held.email_hint, "i•••@corp.example");
    assert_eq!(e.server.asked()[0].header("accept-language"), Some("ru"));

    e.server.push(reply(204, ""));
    resend(&e.http, &held).await.unwrap();
    e.server
        .push(reply(429, r#"{"error":"too_many_attempts"}"#).header("Retry-After", "40"));
    let err = resend(&e.http, &held).await.unwrap_err();
    assert_eq!((err.code.as_str(), err.retry_after), ("too_many_attempts", Some(40)));
    assert_eq!(e.server.lines()[1..], ["POST /portal/api/login/resend"; 2]);
}

/// The mail did not go out, but a recovery code still ends the login.
#[tokio::test]
async fn a_login_is_held_even_when_the_code_was_not_mailed() {
    let e = env().await;
    for (status, error) in [(503, "email_unavailable"), (429, "too_many_attempts")] {
        let mut body = required("email");
        body["error"] = error.into();
        assert_eq!(e.hold(status, body).await.error, error);
    }
}
