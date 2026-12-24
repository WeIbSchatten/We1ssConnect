//! The fixtures hold what the TypeScript app 1.11.5 built from the same input.

use app_core::config::{build_ping_config, build_vpn_config, needs_geo, protocol_label, server_endpoint};
use app_core::model::{Server, Settings};
use app_core::rules::{CustomRules, describe_entries, parse_entries, uses_geo};
use serde_json::{Value, json};

fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../fixtures/config.json")).unwrap()
}

fn servers(f: &Value) -> Vec<Server> {
    serde_json::from_value(f["servers"].clone()).unwrap()
}

#[test]
fn defaults_match_the_typescript_app() {
    let mut expected = fixtures()["defaults"].clone();
    // Newer than the recording: src/lib/types.ts has the same default.
    expected["transparency"] = true.into();
    expected["dataNoticeSeen"] = false.into();
    assert_eq!(serde_json::to_value(Settings::default()).unwrap(), expected);
}

#[test]
fn configs_match_the_typescript_app() {
    let f = fixtures();
    let servers = servers(&f);
    let fallback: Server = serde_json::from_value(f["fallback"].clone()).unwrap();
    let cases = f["configs"].as_array().unwrap();
    assert_eq!(cases.len(), 26);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let settings: Settings = serde_json::from_value(case["settings"].clone()).unwrap();
        let geo = case["geo"].as_bool().unwrap();
        assert_eq!(
            build_vpn_config(&servers, &fallback, &settings, geo),
            case["config"],
            "config {name}"
        );
        assert_eq!(
            needs_geo(&settings),
            case["needsGeo"].as_bool().unwrap(),
            "needs_geo {name}"
        );
        for (server, want) in servers.iter().zip(case["ping"].as_array().unwrap()) {
            assert_eq!(
                &build_ping_config(&server.outbound, &settings),
                want,
                "ping {name} {}",
                server.id
            );
        }
    }
}

#[test]
fn endpoints_and_labels_match_the_typescript_app() {
    let f = fixtures();
    for (server, want) in servers(&f).iter().zip(f["endpoints"].as_array().unwrap()) {
        let got = server_endpoint(&server.outbound);
        assert_eq!(
            serde_json::to_value(got).unwrap(),
            want["endpoint"],
            "endpoint of {}",
            server.id
        );
        assert_eq!(
            protocol_label(&server.outbound),
            want["label"].as_str().unwrap(),
            "label of {}",
            server.id
        );
    }
}

#[test]
fn entries_parse_like_the_typescript_app() {
    for case in fixtures()["parsed"].as_array().unwrap() {
        let line = case["line"].as_str().unwrap().to_string();
        let got = serde_json::to_value(parse_entries(std::slice::from_ref(&line))).unwrap();
        assert_eq!(got, case["parsed"], "entry {line:?}");
    }
}

#[test]
fn only_geo_entries_need_the_rule_files() {
    let rules = |v: Value| serde_json::from_value::<CustomRules>(v).unwrap();
    assert!(!uses_geo(&rules(
        json!({"proxy": ["example.com"], "direct": ["10.0.0.0/8"], "block": []})
    )));
    assert!(uses_geo(&rules(
        json!({"proxy": [], "direct": [], "block": [" GEOSITE:category-ads-all"]})
    )));
}

#[test]
fn describes_a_list_by_its_first_three_entries() {
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(describe_entries(&list(&[])), "");
    assert_eq!(
        describe_entries(&list(&["a.com", "b.com", "c.com", "d.com"])),
        "a.com, b.com, c.com +1"
    );
}
