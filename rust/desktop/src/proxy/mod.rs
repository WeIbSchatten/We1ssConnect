//! The system proxy that browsers and most programs follow.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(windows)]
mod windows;

use app_core::error::Result;
use app_core::state::Store;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
pub use platform::SystemProxy;
#[cfg(windows)]
use windows as platform;

/// Set while the system proxy points at us, so a crash is cleaned up on the next start.
const FLAG: &str = "native.systemProxy";
/// The user's own proxy settings meanwhile.
const PREVIOUS: &str = "native.previousProxy";

/// Points the system at our local ports and remembers what was there.
pub fn turn_on(store: &Store, proxy: &SystemProxy) -> Result<()> {
    if store.item(FLAG).as_deref() != Some("on") {
        let previous = serde_json::to_string(&proxy.read()?).unwrap_or_default();
        store.set_item(PREVIOUS, Some(&previous))?;
        // Written first: a crash half way is undone too.
        store.set_item(FLAG, Some("on"))?;
    }
    proxy.point_at_us()
}

/// Puts the user's settings back; without ours in place it does nothing.
pub fn turn_off(store: &Store, proxy: &SystemProxy) -> Result<()> {
    if store.item(FLAG).as_deref() != Some("on") {
        return Ok(());
    }
    // Versions before this one left only the flag.
    let previous = store
        .item(PREVIOUS)
        .and_then(|saved| serde_json::from_str(&saved).ok())
        .unwrap_or_default();
    proxy.restore(&previous)?;
    store.set_item(PREVIOUS, None)?;
    store.set_item(FLAG, None)
}
