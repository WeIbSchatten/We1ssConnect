use std::path::PathBuf;

/// The window may call these and nothing else.
const COMMANDS: &[&str] = &["call", "open_url", "trace", "vpn_mode_available"];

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
