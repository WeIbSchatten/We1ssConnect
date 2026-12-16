//! geoip.dat and geosite.dat, which the routing presets and geo entries need.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use reqwest::Client;
use serde::Deserialize;

use crate::config::needs_geo;
use crate::error::{AppError, Result};
use crate::model::Settings;
use crate::net;
use crate::rules::parse_entries;
use crate::state::Store;

const FILES: [&str; 2] = ["geoip.dat", "geosite.dat"];
const SOURCE_KEY: &str = "geo.source";
const MAX_AGE_MS: i64 = 7 * 24 * 3600 * 1000;
const FULL_REPO: &str = "runetfreedom/russia-v2ray-rules-dat";
const LITE_REPO: &str = "WeIbSchatten/We1ssConnect";

/// Where the files come from, in the order to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    pub lite: Vec<String>,
    pub full: Vec<String>,
}

impl Default for Sources {
    /// The full set is ~100 MB, the small one ~9 MB. raw.githubusercontent.com goes first:
    /// GitHub's release downloads answer 504 for days at a time.
    fn default() -> Self {
        Self {
            lite: vec![
                format!("https://raw.githubusercontent.com/{LITE_REPO}/geo"),
                format!("https://cdn.jsdelivr.net/gh/{LITE_REPO}@geo"),
            ],
            full: vec![
                format!("https://raw.githubusercontent.com/{FULL_REPO}/release"),
                format!("https://github.com/{FULL_REPO}/releases/latest/download"),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dataset {
    Lite,
    Full,
}

static LITE: LazyLock<HashSet<String>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Lists {
        geosite: Vec<String>,
        geoip: Vec<String>,
    }
    let lists: Lists = serde_json::from_str(include_str!("geo-lite.json")).expect("the file is part of the source");
    let tagged = |prefix: &'static str, names: Vec<String>| names.into_iter().map(move |n| format!("{prefix}:{n}"));
    tagged("geosite", lists.geosite)
        .chain(tagged("geoip", lists.geoip))
        .collect()
});

/// The smallest file set that has every category the settings name.
pub fn dataset(settings: &Settings) -> Dataset {
    let rules = &settings.custom_rules;
    let all: Vec<String> = [&rules.proxy, &rules.direct, &rules.block]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    if all
        .iter()
        .any(|e| e.trim_start().to_ascii_lowercase().starts_with("ext:"))
    {
        return Dataset::Full;
    }
    let parsed = parse_entries(&all);
    let mut used: Vec<&str> = parsed.domain.iter().chain(&parsed.ip).map(String::as_str).collect();
    used.retain(|e| e.starts_with("geosite:") || e.starts_with("geoip:"));
    if settings.ru_direct {
        used.extend(["geosite:category-ru", "geoip:ru"]);
    }
    if settings.block_ads {
        used.push("geosite:category-ads-all");
    }
    if used.iter().all(|c| LITE.contains(*c)) {
        Dataset::Lite
    } else {
        Dataset::Full
    }
}

/// When the older of the two files was saved (ms), or 0 when either is missing.
pub fn updated_at(dir: &Path) -> i64 {
    let saved = |name: &str| {
        let meta = std::fs::metadata(dir.join(name)).ok().filter(|m| m.len() > 0)?;
        let age = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(age.as_millis() as i64)
    };
    FILES.iter().map(|name| saved(name).unwrap_or(0)).min().unwrap_or(0)
}

/// Which set the files on the device came from, by the source an update recorded.
fn stored_dataset(store: &Store, sources: &Sources) -> Option<Dataset> {
    let source = store.item(SOURCE_KEY)?;
    let from = |bases: &[String], repo: &str| source.contains(repo) || bases.iter().any(|b| source.contains(b));
    if from(&sources.full, FULL_REPO) {
        Some(Dataset::Full)
    } else {
        from(&sources.lite, LITE_REPO).then_some(Dataset::Lite)
    }
}

/// Downloads the files the settings need and returns when they were saved.
pub async fn update(store: &Store, client: &Client, dir: &Path, sources: &Sources, settings: &Settings) -> Result<i64> {
    tokio::fs::create_dir_all(dir).await?;
    // The full files hold every lite category too, so they back up a small set GitHub will not serve.
    let lite = if dataset(settings) == Dataset::Lite {
        sources.lite.as_slice()
    } else {
        &[]
    };
    let mut error = AppError::other("no source for the rule files");
    for base in lite.iter().chain(&sources.full) {
        match download_set(client, dir, base).await {
            Ok(files) => {
                store.set_item(SOURCE_KEY, Some(&serde_json::json!(files).to_string()))?;
                return Ok(updated_at(dir));
            }
            Err(err) => error = err,
        }
    }
    Err(error)
}

async fn download_set(client: &Client, dir: &Path, base: &str) -> Result<BTreeMap<&'static str, String>> {
    let files: BTreeMap<_, _> = FILES.iter().map(|name| (*name, format!("{base}/{name}"))).collect();
    for (name, url) in &files {
        net::download(client, url, &dir.join(name), |_, _| {}).await?;
    }
    Ok(files)
}

/// What to do about the rule files before connecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// Connect with them, or no rule needs them.
    Ready,
    /// Connect now and refresh them in the background.
    Stale,
    /// Nothing usable on the device: download first.
    Missing,
}

pub fn readiness(store: &Store, dir: &Path, sources: &Sources, settings: &Settings, now: i64) -> Readiness {
    if !needs_geo(settings) {
        return Readiness::Ready;
    }
    let stored = stored_dataset(store, sources);
    let usable = stored == Some(Dataset::Full) || stored == Some(dataset(settings));
    match updated_at(dir) {
        at if !usable || at == 0 => Readiness::Missing,
        at if now - at > MAX_AGE_MS => Readiness::Stale,
        _ => Readiness::Ready,
    }
}
