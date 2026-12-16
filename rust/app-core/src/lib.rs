//! We1ssConnect's logic, independent of any user interface.

pub mod app;
pub mod config;
pub mod error;
pub mod geo;
pub mod model;
pub mod net;
pub mod portal;
pub mod rules;
pub mod state;
pub mod subscription;
pub mod tunnel;
pub mod updater;

/// Milliseconds since the Unix epoch, as JavaScript's `Date.now()` counts them.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
