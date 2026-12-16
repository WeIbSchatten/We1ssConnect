//! HTTP client of the `we1ssconnect-core` helper.

use std::time::Duration;

use app_core::error::{AppError, Result};
use app_core::subscription::ShareLinks;
use hmac::{Hmac, Mac};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::session::Engine;

/// The code of an error the Xray process reported, as opposed to not answering at all.
const ANSWERED: &str = "core";

#[derive(Clone)]
pub struct Helper {
    base: String,
    token: String,
    http: Client,
}

/// 32 random bytes in hex.
pub fn new_token() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

impl Helper {
    pub fn new(port: u16, token: String) -> Result<Self> {
        // Loopback must not go through the system proxy, which may be this very app.
        let http = Client::builder().no_proxy().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            base: format!("http://127.0.0.1:{port}"),
            token,
            http,
        })
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>, limit: Option<Duration>) -> Result<Value> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        if let Some(limit) = limit {
            request = request.timeout(limit);
        }
        let res = request.send().await?;
        let status = res.status();
        let mut answer: Value = res
            .json()
            .await
            .map_err(|_| AppError::other(format!("the Xray process answered {status}")))?;
        match answer["error"].as_str() {
            Some(error) => Err(AppError::new(ANSWERED, error)),
            None => Ok(answer["value"].take()),
        }
    }

    async fn get(&self, path: &str) -> Result<Value> {
        self.call(Method::GET, path, None, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.call(Method::POST, path, Some(body), None).await
    }

    /// Asks whoever listens on the port to prove it holds the token, without sending it: another
    /// local program could have bound the port before the elevated helper did.
    pub async fn proven(&self) -> bool {
        let nonce = new_token();
        let ask = async {
            let res = self
                .http
                .get(format!("{}/hello?nonce={nonce}", self.base))
                .send()
                .await
                .ok()?;
            let answer: Value = res.json().await.ok()?;
            let proof = hex::decode(answer["value"].as_str()?).ok()?;
            let mut mac = Hmac::<Sha256>::new_from_slice(self.token.as_bytes()).ok()?;
            mac.update(nonce.as_bytes());
            mac.verify_slice(&proof).ok()
        };
        ask.await.is_some()
    }

    /// `{"up": bytes, "down": bytes}` through the servers.
    pub async fn traffic(&self) -> Result<Value> {
        json_text(self.get("/traffic").await?)
    }

    /// `[{"tag", "alive", "delay"}]` from the observatory.
    pub async fn observation(&self) -> Result<Value> {
        json_text(self.get("/observation").await?)
    }

    /// A GET through the running Xray.
    pub async fn http_get(&self, url: &str, ms: u64) -> Result<String> {
        text(self.post("/http", json!({"url": url, "ms": ms})).await?)
    }

    pub async fn version(&self) -> Result<String> {
        text(self.get("/version").await?)
    }

    /// One outbound as a share link.
    pub async fn share_link(&self, outbound: Value) -> Result<String> {
        let config = json!({"outbounds": [outbound]}).to_string();
        let links = text(self.post("/share", json!({"config": config})).await?)?;
        let link = links.lines().map(str::trim).find(|l| !l.is_empty());
        link.map(Into::into).ok_or_else(|| AppError::other("no link"))
    }

    /// Delays through each config's "proxy" outbound with nothing running; -1 marks no answer.
    pub async fn ping(&self, configs: &[Value], url: &str, seconds: u64) -> Result<Vec<i64>> {
        let configs: Vec<String> = configs.iter().map(Value::to_string).collect();
        let body = json!({"configs": configs, "url": url, "seconds": seconds});
        let limit = Duration::from_secs(seconds * 2 + 20);
        let answer = self.call(Method::POST, "/ping", Some(body), Some(limit)).await?;
        serde_json::from_value(answer).map_err(AppError::other)
    }
}

fn text(value: Value) -> Result<String> {
    value
        .as_str()
        .map(Into::into)
        .ok_or_else(|| AppError::other("the Xray process sent no text"))
}

fn json_text(value: Value) -> Result<Value> {
    serde_json::from_str(&text(value)?).map_err(AppError::other)
}

impl Engine for Helper {
    async fn start(&self, config: &Value, target: &str) -> Result<()> {
        self.post("/start", json!({"config": config.to_string(), "target": target}))
            .await
            .map(drop)
    }

    async fn stop(&self) -> Result<()> {
        self.post("/stop", json!({})).await.map(drop)
    }

    async fn set_target(&self, target: &str) -> Result<()> {
        self.post("/target", json!({"target": target})).await.map(drop)
    }

    async fn balancer_target(&self) -> Result<String> {
        // An undecided balancer is an empty value, which the helper leaves out.
        Ok(self.get("/balancer").await?.as_str().unwrap_or_default().into())
    }

    async fn delay(&self, url: &str, tag: &str, ms: u64) -> Result<i64> {
        let answer = self.post("/delay", json!({"url": url, "tag": tag, "ms": ms})).await?;
        answer
            .as_i64()
            .ok_or_else(|| AppError::other("the Xray process sent no delay"))
    }

    async fn running(&self) -> bool {
        self.get("/health").await.is_ok_and(|v| v == true)
    }
}

impl ShareLinks for Helper {
    async fn convert(&self, body: &str) -> Result<Value> {
        match self.post("/convert", json!({"text": body})).await {
            Ok(found) => json_text(found),
            // Xray's message can quote the link, and so the key in it.
            Err(err) if err.code == ANSWERED => Err(AppError::new("no_servers", "no servers found")),
            Err(err) => Err(err),
        }
    }
}
