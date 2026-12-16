//! The panel's client portal: login with a password, then a device token.

use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::error::{AppError, Result};
use crate::model::{Account, Profile};
use crate::net::{self, Request, Response};
use crate::state::Store;
use crate::subscription::{self, ShareLinks};

/// The server's limit for a device name, in bytes; a longer one fails the whole login.
const MAX_DEVICE: usize = 64;

/// What the user types to log in.
pub struct Credentials<'a> {
    pub address: &'a str,
    pub login: &'a str,
    pub password: &'a str,
    /// The language of a mailed code, e.g. "ru".
    pub language: &'a str,
}

/// A login whose password was right and which waits for a code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldLogin {
    pub base: String,
    pub login: String,
    pub challenge: String,
    /// "totp" or "email".
    pub method: String,
    pub email_hint: String,
    /// "two_factor_required", or why the code was not mailed; a recovery code works anyway.
    pub error: String,
}

#[derive(Debug)]
pub enum LoginStep {
    Done(Box<Profile>),
    Held(HeldLogin),
}

fn bad_address() -> AppError {
    AppError::new("bad_address", "not a server address")
}

/// The subscription server's root for the portal API, from whatever form the user typed.
pub fn portal_base(input: &str) -> Result<String> {
    let input = input.trim();
    if input.is_empty() {
        return Err(bad_address());
    }
    let full = if subscription::is_url(input) {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    // Url lower-cases the host and drops a default port, so one server always gives one base.
    let url = Url::parse(&full).map_err(|_| bad_address())?;
    let path = url.path().trim_end_matches('/');
    let path = match path
        .len()
        .checked_sub("/portal".len())
        .and_then(|at| path.split_at_checked(at))
    {
        Some((head, tail)) if tail.eq_ignore_ascii_case("/portal") => head.trim_end_matches('/'),
        _ => path,
    };
    Ok(format!("{}{path}", url.origin().ascii_serialization()))
}

/// The device name cut to the server's limit at a character boundary.
pub fn device_label(name: &str) -> String {
    let name = if name.trim().is_empty() {
        "We1ssConnect desktop"
    } else {
        name
    };
    name[..name.floor_char_boundary(MAX_DEVICE)].into()
}

/// The server's refusal: its error code, `portal_off`, or `http_<status>`.
pub(crate) fn refusal(res: &Response) -> AppError {
    if res.status.as_u16() == 404 {
        return AppError::new("portal_off", "the client portal is off");
    }
    // A proxy's HTML error page has no code: keep the status.
    let body: Value = serde_json::from_str(&res.body).unwrap_or_default();
    let code = body["error"]
        .as_str()
        .map_or_else(|| format!("http_{}", res.status.as_u16()), Into::into);
    let retry_after = res
        .header("retry-after")
        .and_then(|v| v.parse().ok())
        .filter(|s| *s > 0);
    AppError {
        message: code.clone(),
        code,
        retry_after,
    }
}

/// Logs in and saves the subscription as a profile; the password is sent once and never stored.
/// Logging in again with the same server and login refreshes that profile. With a second factor
/// the login is held until `verify` brings its code.
pub async fn login(
    store: &Store,
    client: &Client,
    links: &impl ShareLinks,
    credentials: Credentials<'_>,
    device: &str,
) -> Result<LoginStep> {
    let login = credentials.login.trim();
    let mut base = portal_base(credentials.address)?;
    let body =
        json!({"login": login, "password": credentials.password, "client": "app", "device": device_label(device)});
    let language = [("Accept-Language", credentials.language)];
    let mut res = post(client, &base, "login", &body, &language).await?;
    // A pasted subscription link carries the subscription path; the portal sits at the server root.
    let origin = Url::parse(&base)
        .map_err(|_| bad_address())?
        .origin()
        .ascii_serialization();
    if res.status.as_u16() == 404 && origin != base {
        base = origin;
        res = post(client, &base, "login", &body, &language).await?;
    }
    if let Some(held) = held(&res, &base, login) {
        return Ok(LoginStep::Held(held));
    }
    let profile = finish(store, client, links, &base, login, &res).await?;
    Ok(LoginStep::Done(Box::new(profile)))
}

fn held(res: &Response, base: &str, login: &str) -> Option<HeldLogin> {
    let body: Value = serde_json::from_str(&res.body).ok()?;
    let text = |key: &str| body[key].as_str().map(String::from);
    Some(HeldLogin {
        base: base.into(),
        login: login.into(),
        challenge: text("challenge").filter(|c| !c.is_empty())?,
        method: text("method").filter(|m| ["totp", "email"].contains(&m.as_str()))?,
        email_hint: text("emailHint").unwrap_or_default(),
        error: text("error")?,
    })
}

/// Ends a held login with a code from the app or the mail, or with a recovery code.
pub async fn verify(
    store: &Store,
    client: &Client,
    links: &impl ShareLinks,
    held: &HeldLogin,
    code: &str,
) -> Result<Profile> {
    let body = json!({"challenge": held.challenge, "code": code.trim()});
    let res = post(client, &held.base, "login/verify", &body, &[]).await?;
    finish(store, client, links, &held.base, &held.login, &res).await
}

/// Asks the server to mail a new code for a held login.
pub async fn resend(client: &Client, held: &HeldLogin) -> Result<()> {
    let body = json!({"challenge": held.challenge});
    let res = post(client, &held.base, "login/resend", &body, &[]).await?;
    if res.status.is_success() {
        Ok(())
    } else {
        Err(refusal(&res))
    }
}

/// Saves the profile behind the token of a granted login.
async fn finish(
    store: &Store,
    client: &Client,
    links: &impl ShareLinks,
    base: &str,
    login: &str,
    res: &Response,
) -> Result<Profile> {
    if res.status.as_u16() != 200 {
        return Err(refusal(res));
    }
    let answer: Value = serde_json::from_str(&res.body).unwrap_or_default();
    let token = answer["token"]
        .as_str()
        .ok_or_else(|| AppError::other("the server sent no token"))?;

    let same = |a: &Account| a.base == base && a.login.to_lowercase() == login.to_lowercase();
    let existing = store
        .get()
        .profiles
        .into_iter()
        .find(|p| p.account.as_ref().is_some_and(same));
    let previous = existing.as_ref().and_then(|p| p.account.clone());
    let account = Account {
        login: previous.as_ref().map_or_else(|| login.into(), |a| a.login.clone()),
        token: token.into(),
        expired: false,
        base: base.into(),
    };
    let address = format!("{base}/portal/api/sub");
    let profile = match subscription::fetch(client, links, &address, existing.as_ref(), Some(&account)).await {
        Ok(profile) => profile,
        Err(err) => {
            // Without a profile nobody could sign this device out later.
            sign_out(client, &account).await;
            return Err(err);
        }
    };
    store.update(|s| s.upsert(profile.clone()))?;
    if let Some(old) = previous.filter(|old| old.token != account.token) {
        sign_out(client, &old).await;
    }
    Ok(profile)
}

async fn post(client: &Client, base: &str, path: &str, body: &Value, headers: &[(&str, &str)]) -> Result<Response> {
    let request = Request {
        json: Some(body.clone()),
        headers,
        ..Request::default()
    };
    net::request(client, Method::POST, &format!("{base}/portal/api/{path}"), request).await
}

async fn sign_out(client: &Client, account: &Account) {
    let url = format!("{}/portal/api/logout", account.base);
    let request = Request {
        token: Some(&account.token),
        ..Request::default()
    };
    let _ = net::request(client, Method::POST, &url, request).await;
}

/// Removes a profile; an account's device is signed out, and an unreachable server does not block it.
pub async fn remove_profile(store: &Store, client: &Client, id: &str) -> Result<()> {
    let account = store.get().profile(id).and_then(|p| p.account.clone());
    store.update(|s| s.remove_profile(id))?;
    if let Some(account) = account {
        sign_out(client, &account).await;
    }
    Ok(())
}
