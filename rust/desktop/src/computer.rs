//! What a connection needs from this computer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::error::Result;
use app_core::state::Store;
use engine::client::Helper;
use engine::desktop_config::Os;
use engine::elevate;
use engine::process::LocalHelper;
use engine::session::System;

use crate::proxy::{self, SystemProxy};

/// Set while the elevated helper runs, so the next start can tell it died with the app.
const HELPER_FLAG: &str = "native.tunHelper";

pub struct Computer {
    core: PathBuf,
    dir: PathBuf,
    store: Arc<Store>,
    local: LocalHelper,
    proxy: SystemProxy,
}

impl Computer {
    pub fn new(core: PathBuf, dir: PathBuf, store: Arc<Store>) -> Self {
        Self {
            local: LocalHelper::new(&core),
            core,
            dir,
            store,
            proxy: SystemProxy::new(),
        }
    }

    /// The user's own Xray process; it also reads share links and measures delays.
    pub async fn tools(&self) -> Result<Helper> {
        self.local.get().await
    }

    /// Cleans up after a crash. True means an elevated helper died with the app; on Linux its
    /// DNS takeover may remain.
    pub fn recover(&self) -> bool {
        let _ = proxy::turn_off(&self.store, &self.proxy);
        let died = self.store.item(HELPER_FLAG).as_deref() == Some("on");
        self.helper_ended();
        elevate::remove_old_tokens(&self.dir);
        died
    }
}

impl System for Computer {
    type Engine = Helper;

    async fn local(&self) -> Result<Helper> {
        self.tools().await
    }

    async fn elevated(&self) -> Result<Helper> {
        let helper = elevate::launch(&self.core, &self.dir).await?;
        self.store.set_item(HELPER_FLAG, Some("on"))?;
        Ok(helper)
    }

    fn helper_ended(&self) {
        if self.store.item(HELPER_FLAG).is_some() {
            let _ = self.store.set_item(HELPER_FLAG, None);
        }
    }

    async fn set_proxy(&self, on: bool) -> Result<()> {
        if on {
            proxy::turn_on(&self.store, &self.proxy)
        } else {
            proxy::turn_off(&self.store, &self.proxy)
        }
    }
}

/// This system for a VPN config.
pub async fn this_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Macos
    } else {
        Os::Linux {
            resolved: resolved_manages_dns().await,
        }
    }
}

/// Xray's DNS takeover goes through resolvectl and needs systemd-resolved running.
async fn resolved_manages_dns() -> bool {
    let run = async |program: &str, arguments: &[&str]| {
        let output = tokio::process::Command::new(program)
            .args(arguments)
            .output()
            .await
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    run("systemctl", &["is-active", "systemd-resolved"]).await.as_deref() == Some("active")
        && run("resolvectl", &["status"]).await.is_some()
}

#[cfg(embedded_core)]
static CORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/we1ssconnect-core"));

/// The Xray helper: next to the program, or unpacked from it into the user's folder.
pub fn core_program(dir: &Path) -> Result<PathBuf> {
    #[cfg(embedded_core)]
    return unpack(CORE, &dir.join("core"));
    #[cfg(not(embedded_core))]
    {
        let _ = dir;
        let name = if cfg!(windows) {
            "we1ssconnect-core.exe"
        } else {
            "we1ssconnect-core"
        };
        Ok(std::env::current_exe()?.with_file_name(name))
    }
}

/// Writes the program under the name of its checksum, unless exactly those bytes are there.
#[cfg_attr(not(embedded_core), allow(dead_code))]
fn unpack(program: &[u8], dir: &Path) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(program);
    let name = hash.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>();
    let target = dir.join(format!("we1ssconnect-core-{name}"));
    if std::fs::read(&target).is_ok_and(|found| Sha256::digest(&found) == hash) {
        return Ok(target);
    }
    std::fs::create_dir_all(dir)?;
    for old in std::fs::read_dir(dir)?.flatten() {
        let _ = std::fs::remove_file(old.path());
    }
    let part = dir.join("we1ssconnect-core.part");
    std::fs::write(&part, program)?;
    #[cfg(unix)]
    std::fs::set_permissions(&part, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    std::fs::rename(&part, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unpacked_core_is_replaced_when_it_is_not_exactly_ours() {
        let dir = tempfile::tempdir().unwrap();
        let first = unpack(b"core one", dir.path()).unwrap();
        std::fs::write(&first, b"tampered").unwrap();
        assert_eq!(unpack(b"core one", dir.path()).unwrap(), first);
        assert_eq!(std::fs::read(&first).unwrap(), b"core one");

        let second = unpack(b"core two", dir.path()).unwrap();
        assert_ne!(first, second);
        assert!(!first.exists(), "an old version does not pile up");
    }
}
