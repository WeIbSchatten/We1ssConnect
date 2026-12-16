//! Opens the app's data, the first time from what versions up to 1.11 left in the preferences.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::error::Result;
use app_core::state::Store;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::phone::{Android, Device, Phone};

pub type App = app_core::app::App<Phone>;

const KEPT: [&str; 2] = ["state.v1", "geo.source"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub data: PathBuf,
    /// Where the VPN service looks for the rule files.
    pub geo: PathBuf,
    pub version: String,
    pub device: Device,
}

pub async fn open(android: Arc<dyn Android>, setup: Setup) -> Result<Arc<App>> {
    let file = setup.data.join("store.json");
    import(android.as_ref(), &file)?;
    let store = Arc::new(Store::open(&file)?);
    let phone = Phone::new(android.clone(), setup.device);
    let app = Arc::new(App::new(phone, store, setup.geo, &setup.version)?);
    let (mut changes, shared) = (app.store.subscribe(), app.clone());
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            android.event("state", &shared.store.get().view().to_string());
        }
    });
    Ok(app)
}

/// The old copy holds device tokens, so it goes away once the new file is safely there.
fn import(android: &dyn Android, file: &Path) -> Result<()> {
    if !file.exists() {
        let old: Map<String, Value> = serde_json::from_str(&android.ask("old_data", "null")?)
            .ok()
            .and_then(|mut answer: Value| serde_json::from_value(answer["ok"].take()).ok())
            .unwrap_or_default();
        let kept: Map<String, Value> = old
            .into_iter()
            .filter(|(key, value)| KEPT.contains(&key.as_str()) && value.is_string())
            .collect();
        if kept.is_empty() {
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = file.with_added_extension("part");
        std::fs::write(&part, Value::Object(kept).to_string())?;
        std::fs::rename(&part, file)?;
    }
    android.ask("forget_old_data", "null").map(drop)
}
