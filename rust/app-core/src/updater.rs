//! Finds a newer release on GitHub.

use std::cmp::Ordering;

use reqwest::{Client, Method};
use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, Result};
use crate::net::{self, Request};

pub const LATEST: &str = "https://api.github.com/repos/WeIbSchatten/We1ssConnect/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub size: u64,
    pub page: String,
}

/// Compares dotted versions such as 1.0.0 and v1.0.12.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parts = |v: &str| -> Vec<u64> {
        let number = |part: &str| {
            let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
            part[..digits].parse().unwrap_or(0)
        };
        v.trim_start_matches('v').split(['.', '-']).map(number).collect()
    };
    let (mut a, mut b) = (parts(a), parts(b));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a.cmp(&b)
}

/// The release as an update for this build, whose file name ends with `-<asset>`.
pub fn pick_update(release: &Value, current: &str, asset: &str) -> Option<Update> {
    let version = release["tag_name"].as_str()?.trim_start_matches('v');
    if compare_versions(version, current) != Ordering::Greater {
        return None;
    }
    let suffix = format!("-{asset}");
    let mut files = release["assets"].as_array()?.iter();
    let file = files.find(|a| a["name"].as_str().is_some_and(|name| name.ends_with(&suffix)))?;
    Some(Update {
        version: version.into(),
        notes: release["body"].as_str().unwrap_or_default().into(),
        url: file["browser_download_url"].as_str()?.into(),
        size: file["size"].as_u64().unwrap_or(0),
        page: release["html_url"].as_str().unwrap_or_default().into(),
    })
}

pub async fn check(client: &Client, url: &str, current: &str, asset: &str) -> Result<Option<Update>> {
    let res = net::request(client, Method::GET, url, Request::default()).await?;
    if !res.status.is_success() {
        return Err(AppError::other(format!("HTTP {}", res.status.as_u16())));
    }
    let release = serde_json::from_str(&res.body).map_err(|_| AppError::other("GitHub sent no release"))?;
    Ok(pick_update(&release, current, asset))
}
