//! Downloads subscriptions and turns them into servers.

use std::collections::HashSet;
use std::future::Future;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use regex::Regex;
use reqwest::{Client, Method};
use serde_json::Value;
use url::Url;

use crate::error::{AppError, Result};
use crate::model::{Account, Profile, Server, UserInfo};
use crate::net::{self, Request};
use crate::now_ms;
use crate::portal;
use crate::state::{Store, new_id};

/// Tells the panel that this app can hide servers, so it may serve company clients.
const FEATURES: (&str, &str) = ("X-We1ssConnect-Features", "auto-only");
const POLICY: &str = "X-We1ssBoard-Policy";
const STALE_MS: i64 = 12 * 3600 * 1000;

/// Turns share links or a whole subscription body into Xray JSON; Xray's own parser does it.
pub trait ShareLinks: Sync {
    fn convert(&self, text: &str) -> impl Future<Output = Result<Value>> + Send;
}

static TELEGRAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(tg://(proxy|socks)|https://t\.me/(proxy|socks|webproxy))\?").expect("the pattern is a constant")
});

/// Parses "upload=1; download=2; total=3; expire=4" (the subscription-userinfo header).
pub fn parse_user_info(header: Option<&str>) -> Option<UserInfo> {
    let mut info = UserInfo::default();
    let mut known = false;
    for part in header?.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let Some(value) = value.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let slot = match key.as_str() {
            "upload" => &mut info.upload,
            "download" => &mut info.download,
            "total" => &mut info.total,
            "expire" => &mut info.expire,
            _ => continue,
        };
        *slot = value as i64;
        known |= key != "upload";
    }
    known.then_some(info)
}

fn decode_base64(text: &str) -> Option<String> {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let bytes = STANDARD_NO_PAD.decode(clean).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// profile-title is plain text or "base64:<text>".
pub fn parse_title(header: Option<&str>) -> Option<String> {
    let value = header?.trim();
    let title = match value.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("base64:") => decode_base64(&value[7..])?,
        _ => value.to_string(),
    };
    (!title.is_empty()).then_some(title)
}

/// Telegram proxy links in a subscription body, which may be plain or base64 text.
pub fn telegram_links(body: &str) -> Vec<String> {
    let body = body.trim();
    let text = if body.contains("://") {
        body.to_string()
    } else {
        decode_base64(body).unwrap_or_default()
    };
    let mut seen = HashSet::new();
    let links = text.lines().map(str::trim).filter(|line| TELEGRAM.is_match(line));
    links
        .filter(|line| seen.insert(line.to_string()))
        .map(Into::into)
        .collect()
}

pub fn is_url(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    text.starts_with("http://") || text.starts_with("https://")
}

async fn to_servers(links: &impl ShareLinks, text: &str, previous: &[Server]) -> Result<Vec<Server>> {
    let json = links.convert(text).await?;
    let mut taken = HashSet::new();
    let outbounds = json["outbounds"].as_array().cloned().unwrap_or_default();
    let servers = outbounds.into_iter().enumerate().map(|(i, outbound)| {
        let tag = outbound["tag"].as_str().filter(|tag| !tag.is_empty()).map(Into::into);
        let name = tag.unwrap_or_else(|| format!("{} {}", outbound["protocol"].as_str().unwrap_or("server"), i + 1));
        // Keep ids (and so the selection) of servers that are still there after a refresh.
        let known = previous.iter().find(|p| p.name == name && !taken.contains(&p.id));
        let id = known.map_or_else(new_id, |p| p.id.clone());
        taken.insert(id.clone());
        Server {
            id,
            name,
            outbound,
            ping: None,
        }
    });
    Ok(servers.collect())
}

/// Downloads a subscription. With an account it is the portal's, fetched with the device token.
pub async fn fetch(
    client: &Client,
    links: &impl ShareLinks,
    address: &str,
    existing: Option<&Profile>,
    account: Option<&Account>,
) -> Result<Profile> {
    let address = address.trim();
    let account = account.or_else(|| existing?.account.as_ref());
    let headers: &[_] = if account.is_some() { &[FEATURES] } else { &[] };
    let request = Request {
        token: account.map(|a| a.token.as_str()),
        headers,
        json: None,
    };
    let res = net::request(client, Method::GET, address, request).await?;
    match res.status.as_u16() {
        401 if account.is_some() => return Err(AppError::new("unauthorized", "unauthorized")),
        403 if account.is_some() => return Err(portal::refusal(&res)),
        200..300 => {}
        status => return Err(AppError::other(format!("HTTP {status}"))),
    }
    let policy = res.header(POLICY).unwrap_or_default();
    let restricted = account.is_some() && policy.split(',').any(|p| p.trim().eq_ignore_ascii_case(FEATURES.1));
    let servers = to_servers(links, &res.body, existing.map_or(&[], |p| &p.servers)).await?;
    let telegram = if restricted {
        Vec::new()
    } else {
        telegram_links(&res.body)
    };
    if servers.is_empty() && telegram.is_empty() {
        return Err(AppError::new("no_servers", "no servers in the subscription"));
    }
    // A name the user gave (or the first title) stays across refreshes.
    let name = existing
        .map(|p| p.name.clone())
        .or_else(|| parse_title(res.header("profile-title")));
    Ok(Profile {
        id: existing.map_or_else(new_id, |p| p.id.clone()),
        name: name.unwrap_or_else(|| default_name(address, account)),
        url: Some(address.into()),
        updated_at: now_ms(),
        user_info: parse_user_info(res.header("subscription-userinfo")),
        servers,
        telegram,
        account: account.map(|a| Account {
            expired: false,
            ..a.clone()
        }),
        restricted,
        other: existing.map(|p| p.other.clone()).unwrap_or_default(),
    })
}

/// "login @ host:port" for a portal login, else the host.
fn default_name(address: &str, account: Option<&Account>) -> String {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(Url::host_str).unwrap_or(address);
    let host = url
        .as_ref()
        .and_then(Url::port)
        .map_or_else(|| host.into(), |port| format!("{host}:{port}"));
    account.map_or(host.clone(), |a| format!("{} @ {host}", a.login))
}

/// Adds a subscription URL, or share links as a group of their own named `name`, else `group_name`.
/// Returns how many servers were added.
pub async fn add_from_text(
    store: &Store,
    client: &Client,
    links: &impl ShareLinks,
    text: &str,
    name: Option<&str>,
    group_name: &str,
) -> Result<usize> {
    let text = text.trim();
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    if text.is_empty() {
        return Err(AppError::new("empty", "empty"));
    }
    let profile = if is_url(text) && !text.contains('\n') {
        let existing = store
            .get()
            .profiles
            .into_iter()
            .find(|p| p.url.as_deref() == Some(text));
        let mut profile = fetch(client, links, text, existing.as_ref(), None).await?;
        if let Some(name) = name {
            profile.name = name.into();
        }
        profile
    } else {
        let servers = to_servers(links, text, &[]).await?;
        if servers.is_empty() {
            return Err(AppError::new("no_servers", "no servers found"));
        }
        let name = name.unwrap_or(group_name).into();
        Profile {
            id: new_id(),
            name,
            updated_at: now_ms(),
            servers,
            ..Profile::default()
        }
    };
    let added = profile.servers.len();
    store.update(|s| s.upsert(profile))?;
    Ok(added)
}

/// Re-downloads one subscription. Keys without a subscription have nothing to refresh.
pub async fn refresh(store: &Store, client: &Client, links: &impl ShareLinks, id: &str) -> Result<()> {
    let Some(profile) = store.get().profile(id).cloned() else {
        return Ok(());
    };
    let Some(address) = profile.url.clone() else {
        return Ok(());
    };
    let result = fetch(client, links, &address, Some(&profile), None).await;
    let token = |p: &Profile| p.account.as_ref().map(|a| a.token.clone());
    let sent = token(&profile);
    store.update(|state| {
        // A login during the request replaced the token; that newer profile wins over this answer.
        let Some(current) = state.profiles.iter_mut().find(|p| p.id == id && token(p) == sent) else {
            return;
        };
        match &result {
            Ok(fresh) => *current = fresh.clone(),
            // A revoked device token keeps the old servers working and asks for a new login.
            Err(err) if err.code == "unauthorized" => {
                if let Some(account) = &mut current.account {
                    account.expired = true;
                }
            }
            Err(_) => {}
        }
    })?;
    result.map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RefreshFailure {
    pub name: String,
    pub error: AppError,
}

/// Refreshes every subscription and reports those that failed.
pub async fn refresh_all(store: &Store, client: &Client, links: &impl ShareLinks) -> Vec<RefreshFailure> {
    let mut failures = Vec::new();
    for profile in store.get().profiles {
        if let Err(error) = refresh(store, client, links, &profile.id).await {
            failures.push(RefreshFailure {
                name: profile.name,
                error,
            });
        }
    }
    failures
}

/// Quietly refreshes subscriptions not updated for 12 hours; a failure is tried again next time.
pub async fn refresh_stale(store: &Store, client: &Client, links: &impl ShareLinks, now: i64) {
    for profile in store.get().profiles {
        if now - profile.updated_at >= STALE_MS {
            let _ = refresh(store, client, links, &profile.id).await;
        }
    }
}
