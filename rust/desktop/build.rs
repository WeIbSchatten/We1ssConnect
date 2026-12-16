use std::path::PathBuf;

/// The window may call these and nothing else.
const COMMANDS: &[&str] = &[
    "add_from_text",
    "apply_selection",
    "balancer_target",
    "check_update",
    "connect",
    "disconnect",
    "exit_ip",
    "geo_updated_at",
    "install_update",
    "login",
    "verify_login",
    "resend_login_code",
    "observation",
    "open_url",
    "ping_all",
    "refresh_all",
    "refresh_profile",
    "refresh_stale",
    "remove_profile",
    "remove_server",
    "select_server",
    "server_pings",
    "set_kill_switch",
    "share_link",
    "snapshot",
    "trace",
    "traffic",
    "update_geo",
    "update_settings",
    "vpn_mode_available",
    "xray_version",
];

fn main() {
    // The Linux release is one file, so it carries the Xray helper inside.
    println!("cargo::rustc-check-cfg=cfg(embedded_core)");
    println!("cargo::rerun-if-env-changed=WE1SSCONNECT_EMBED_CORE");
    if let Some(core) = std::env::var_os("WE1SSCONNECT_EMBED_CORE").map(PathBuf::from) {
        println!("cargo::rerun-if-changed={}", core.display());
        let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("we1ssconnect-core");
        std::fs::copy(&core, out).expect("WE1SSCONNECT_EMBED_CORE names the built helper");
        println!("cargo::rustc-cfg=embedded_core");
    }
    let attributes = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes).expect("tauri.conf.json and the capabilities are valid");
}
