//! HTTP outside the tunnel: subscriptions, the portal and file downloads.

use std::path::Path;
use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{Client, Method, StatusCode};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, Result};

const MAX_BODY: usize = 16 << 20;
/// About every 512 KB, so progress events do not flood the window.
const PROGRESS_STEP: u64 = 512 << 10;

pub fn client(version: &str) -> Result<Client> {
    let builder = Client::builder()
        .user_agent(format!("We1ssConnect/{version}"))
        .connect_timeout(Duration::from_secs(15));
    #[cfg(target_os = "android")]
    let builder = android_roots()
        .into_iter()
        .fold(builder, reqwest::ClientBuilder::add_root_certificate);
    Ok(builder.build()?)
}

/// The authorities Android trusts. rustls looks for them only where Linux keeps them, and without
/// any it refuses every server. Newer systems update them in the first folder.
#[cfg(target_os = "android")]
fn android_roots() -> Vec<reqwest::Certificate> {
    const FOLDERS: [&str; 2] = ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"];
    let read = |folder: &str| -> Vec<reqwest::Certificate> {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        files
            .filter_map(|f| reqwest::Certificate::from_pem(&std::fs::read(f.path()).ok()?).ok())
            .collect()
    };
    FOLDERS
        .into_iter()
        .map(read)
        .find(|roots| !roots.is_empty())
        .unwrap_or_default()
}

pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

#[derive(Default)]
pub struct Request<'a> {
    pub token: Option<&'a str>,
    pub headers: &'a [(&'a str, &'a str)],
    pub json: Option<serde_json::Value>,
}

pub async fn request(client: &Client, method: Method, url: &str, options: Request<'_>) -> Result<Response> {
    let mut builder = client
        .request(method, url)
        .header("Accept", "*/*")
        .timeout(Duration::from_secs(30));
    if let Some(token) = options.token {
        builder = builder.bearer_auth(token);
    }
    for (name, value) in options.headers {
        builder = builder.header(*name, *value);
    }
    if let Some(json) = &options.json {
        builder = builder.json(json);
    }
    let mut res = builder.send().await?;
    let (status, headers) = (res.status(), res.headers().clone());
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(AppError::other("the answer is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Response {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Saves a file under a temporary name first, so a broken download never replaces a good file.
pub async fn download(client: &Client, url: &str, target: &Path, mut progress: impl FnMut(u64, u64)) -> Result<()> {
    let part = target.with_added_extension("part");
    let result = async {
        let mut res = client.get(url).timeout(Duration::from_secs(600)).send().await?;
        if res.status() != StatusCode::OK {
            return Err(AppError::other(format!("HTTP {}", res.status().as_u16())));
        }
        let total = res.content_length().unwrap_or(0);
        let mut file = tokio::fs::File::create(&part).await?;
        let (mut done, mut reported) = (0, 0);
        while let Some(chunk) = res.chunk().await? {
            file.write_all(&chunk).await?;
            done += chunk.len() as u64;
            if done - reported >= PROGRESS_STEP {
                reported = done;
                progress(done, total);
            }
        }
        file.sync_all().await?;
        drop(file);
        if done == 0 {
            return Err(AppError::other("the downloaded file is empty"));
        }
        progress(done, total);
        tokio::fs::rename(&part, target).await?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}
