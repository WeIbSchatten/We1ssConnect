//! HTTP outside the tunnel: subscriptions, the portal and file downloads.

use std::path::Path;
use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{Client, Method, StatusCode};
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

use crate::error::{AppError, Result};

const MAX_BODY: usize = 16 << 20;
/// Nothing arrives for this long: the download is given up.
const STALLED: Duration = Duration::from_secs(60);
/// About every 512 KB, so progress events do not flood the window.
const PROGRESS_STEP: u64 = 512 << 10;

pub fn client(version: &str) -> Result<Client> {
    let builder = Client::builder()
        .user_agent(format!("We1ssConnect/{version}"))
        .connect_timeout(Duration::from_secs(15));
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let builder = builder.use_preconfigured_tls(roots::tls(roots::system())?);
    Ok(builder.build()?)
}

/// The authorities a phone trusts. rustls does not look for them where Android keeps them and cannot
/// ask iOS, and without any it refuses every server.
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod roots {
    #[cfg(not(target_os = "ios"))]
    use std::path::Path;
    use std::sync::Arc;

    #[cfg(not(target_os = "ios"))]
    use rustls::pki_types::{CertificateDer, pem::PemObject};
    use rustls::{ClientConfig, RootCertStore};

    use crate::error::{AppError, Result};

    /// Newer systems update theirs in the first folder.
    #[cfg(target_os = "android")]
    pub fn system() -> RootCertStore {
        ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"]
            .into_iter()
            .map(|folder| read(folder.as_ref()))
            .find(|roots| !roots.is_empty())
            .unwrap_or_else(RootCertStore::empty)
    }

    /// iOS does not list its own: Mozilla's list, as of the build.
    #[cfg(target_os = "ios")]
    pub fn system() -> RootCertStore {
        webpki_roots::TLS_SERVER_ROOTS.iter().cloned().collect()
    }

    /// Skips what rustls cannot use: a vendor's odd certificate must not stop the app.
    #[cfg(not(target_os = "ios"))]
    pub fn read(folder: &Path) -> RootCertStore {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let found = files.filter_map(|f| CertificateDer::from_pem_slice(&std::fs::read(f.path()).ok()?).ok());
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(found);
        roots
    }

    pub fn tls(roots: RootCertStore) -> Result<ClientConfig> {
        // The provider reqwest itself brings, the same on the computer.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(AppError::other)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(config)
    }

    #[cfg(test)]
    mod tests {
        use base64::Engine;
        use base64::prelude::BASE64_STANDARD;

        use super::*;

        #[test]
        fn an_odd_certificate_does_not_stop_the_app() {
            let dir = tempfile::tempdir().unwrap();
            let pem = |der: &[u8]| {
                let body = BASE64_STANDARD.encode(der);
                format!("-----BEGIN CERTIFICATE-----\n{body}\n-----END CERTIFICATE-----\nCertificate:\n  text\n")
            };
            let good = rustls_native_certs::load_native_certs().certs;
            let good = good
                .into_iter()
                .find(|c| RootCertStore::empty().add(c.clone()).is_ok())
                .unwrap();
            std::fs::write(dir.path().join("1.0"), pem(b"not a certificate")).unwrap();
            std::fs::write(dir.path().join("2.0"), pem(&good)).unwrap();
            std::fs::write(dir.path().join("3.0"), "no PEM here").unwrap();
            let roots = read(dir.path());
            assert_eq!(roots.len(), 1);
            let client = reqwest::Client::builder().use_preconfigured_tls(tls(roots).unwrap());
            client.build().unwrap();
        }
    }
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
pub async fn download(client: &Client, url: &str, target: &Path, progress: impl FnMut(u64, u64)) -> Result<()> {
    download_unless_stalled(client, url, target, STALLED, progress).await
}

/// A slow download may take any time; one where nothing arrives for `limit` ends.
pub async fn download_unless_stalled(
    client: &Client,
    url: &str,
    target: &Path,
    limit: Duration,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    let stalled = |_| AppError::new("network", "the download stalled");
    let part = target.with_added_extension("part");
    let result = async {
        let mut res = timeout(limit, client.get(url).send()).await.map_err(stalled)??;
        if res.status() != StatusCode::OK {
            return Err(AppError::other(format!("HTTP {}", res.status().as_u16())));
        }
        let total = res.content_length().unwrap_or(0);
        let mut file = tokio::fs::File::create(&part).await?;
        let (mut done, mut reported) = (0, 0);
        while let Some(chunk) = timeout(limit, res.chunk()).await.map_err(stalled)?? {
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
