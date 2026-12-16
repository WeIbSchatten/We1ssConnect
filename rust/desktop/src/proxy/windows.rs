//! The per-user WinINet proxy.

use app_core::error::Result;
use engine::desktop_config::HTTP_PORT;
use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
const BYPASS: &str =
    "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.2*;172.30.*;172.31.*;192.168.*;<local>";

pub struct SystemProxy {
    key: String,
}

impl Default for SystemProxy {
    fn default() -> Self {
        Self::at(SETTINGS)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    enabled: bool,
    server: Option<String>,
    bypass: Option<String>,
}

fn ours() -> String {
    format!("127.0.0.1:{HTTP_PORT}")
}

impl SystemProxy {
    /// Another key under HKEY_CURRENT_USER, so tests leave the real settings alone.
    pub fn at(key: &str) -> Self {
        Self { key: key.into() }
    }

    fn open(&self) -> Result<RegKey> {
        Ok(RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(&self.key, KEY_READ | KEY_WRITE)?)
    }

    pub fn read(&self) -> Result<Saved> {
        let key = self.open()?;
        let server: Option<String> = key.get_value("ProxyServer").ok();
        // A version that crashed without a trace left our own address: that is not the user's proxy.
        if server.as_deref() == Some(ours().as_str()) {
            return Ok(Saved::default());
        }
        let enabled = key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 0;
        Ok(Saved {
            enabled,
            server,
            bypass: key.get_value("ProxyOverride").ok(),
        })
    }

    pub fn point_at_us(&self) -> Result<()> {
        self.write(&Saved {
            enabled: true,
            server: Some(ours()),
            bypass: Some(BYPASS.into()),
        })
    }

    pub fn restore(&self, saved: &Saved) -> Result<()> {
        self.write(saved)
    }

    fn write(&self, settings: &Saved) -> Result<()> {
        let key = self.open()?;
        for (name, value) in [("ProxyServer", &settings.server), ("ProxyOverride", &settings.bypass)] {
            match value {
                Some(value) => key.set_value(name, value)?,
                None => match key.delete_value(name) {
                    Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                    _ => {}
                },
            }
        }
        key.set_value("ProxyEnable", &u32::from(settings.enabled))?;
        if self.key == SETTINGS {
            tell_running_programs()?;
        }
        Ok(())
    }
}

/// Running programs re-read the proxy only when told the settings changed.
#[allow(unsafe_code)]
fn tell_running_programs() -> Result<()> {
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };
    for option in [INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_OPTION_REFRESH] {
        // SAFETY: both options take no handle and no buffer.
        if unsafe { InternetSetOptionW(std::ptr::null(), option, std::ptr::null(), 0) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use app_core::state::Store;

    use super::*;
    use crate::proxy::{turn_off, turn_on};

    /// A key of its own per test, never the real settings.
    struct TestKey(String);

    impl TestKey {
        fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                r"Software\We1ssConnect-test-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            );
            RegKey::predef(HKEY_CURRENT_USER).create_subkey(&name).unwrap();
            Self(name)
        }

        fn values(&self) -> (Option<u32>, Option<String>, Option<String>) {
            let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&self.0).unwrap();
            (
                key.get_value("ProxyEnable").ok(),
                key.get_value("ProxyServer").ok(),
                key.get_value("ProxyOverride").ok(),
            )
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0);
        }
    }

    fn office() -> Saved {
        Saved {
            enabled: true,
            server: Some("proxy.office:3128".into()),
            bypass: Some("*.office".into()),
        }
    }

    fn fixture() -> (TestKey, SystemProxy, tempfile::TempDir, Store) {
        let (key, dir) = (TestKey::new(), tempfile::tempdir().unwrap());
        let (proxy, store) = (
            SystemProxy::at(&key.0),
            Store::open(dir.path().join("store.json")).unwrap(),
        );
        (key, proxy, dir, store)
    }

    #[test]
    fn the_users_own_proxy_comes_back() {
        let (key, proxy, _dir, store) = fixture();
        proxy.restore(&office()).unwrap();
        turn_on(&store, &proxy).unwrap();
        assert_eq!(
            (key.values().0, key.values().1.as_deref()),
            (Some(1), Some("127.0.0.1:10809"))
        );
        assert!(key.values().2.unwrap().contains("192.168.*"));
        // A reconnect must not take our own address for the user's.
        turn_on(&store, &proxy).unwrap();
        turn_off(&store, &proxy).unwrap();
        assert_eq!(proxy.read().unwrap(), office());
    }

    #[test]
    fn without_a_proxy_of_their_own_nothing_is_left_behind() {
        let (key, proxy, _dir, store) = fixture();
        turn_on(&store, &proxy).unwrap();
        turn_off(&store, &proxy).unwrap();
        assert_eq!(key.values(), (Some(0), None, None));
    }

    #[test]
    fn after_a_crash_the_next_start_puts_it_back() {
        let (_key, proxy, dir, store) = fixture();
        proxy.restore(&office()).unwrap();
        turn_on(&store, &proxy).unwrap();
        drop(store);
        let next = Store::open(dir.path().join("store.json")).unwrap();
        turn_off(&next, &proxy).unwrap();
        assert_eq!(proxy.read().unwrap(), office());
    }

    #[test]
    fn a_crash_of_an_earlier_version_is_cleaned_up_too() {
        let (key, proxy, _dir, store) = fixture();
        proxy.point_at_us().unwrap();
        store.set_item("native.systemProxy", Some("on")).unwrap();
        turn_off(&store, &proxy).unwrap();
        assert_eq!(key.values(), (Some(0), None, None));
    }

    #[test]
    fn a_proxy_we_did_not_set_is_never_touched() {
        let (_key, proxy, _dir, store) = fixture();
        proxy.restore(&office()).unwrap();
        turn_off(&store, &proxy).unwrap();
        assert_eq!(proxy.read().unwrap(), office());
    }
}
