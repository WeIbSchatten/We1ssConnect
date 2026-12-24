//! The user's profiles and settings, saved as the JSON file every desktop version has used.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tokio::sync::watch;

use crate::error::Result;
use crate::model::{AUTO_ID, Profile, Server, Settings};

const KEY: &str = "state.v1";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub profiles: Vec<Profile>,
    pub selected_id: Option<String>,
    pub settings: Settings,
}

/// What the tunnel should use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Selection<'a> {
    /// The balancer picks.
    Auto,
    Pinned(&'a Server),
}

impl State {
    /// Every server the tunnel may use, restricted ones included.
    pub fn servers(&self) -> Vec<Server> {
        self.profiles.iter().flat_map(|p| &p.servers).cloned().collect()
    }

    /// Servers the user may see, copy and pin.
    pub fn visible_servers(&self) -> impl Iterator<Item = &Server> {
        self.profiles.iter().filter(|p| !p.restricted).flat_map(|p| &p.servers)
    }

    /// The chosen server. Nothing valid chosen means the first one the user can see, or the
    /// balancer when every server is hidden by policy.
    pub fn selection(&self) -> Selection<'_> {
        let chosen = self.selected_id.as_deref();
        let mut hidden = self.profiles.iter().filter(|p| p.restricted).flat_map(|p| &p.servers);
        if chosen == Some(AUTO_ID) || hidden.any(|s| Some(s.id.as_str()) == chosen) {
            return Selection::Auto;
        }
        self.visible_servers()
            .find(|s| Some(s.id.as_str()) == chosen)
            .or_else(|| self.visible_servers().next())
            .map_or(Selection::Auto, Selection::Pinned)
    }

    /// The server with the lowest known delay, else the first one.
    pub fn fastest(&self) -> Option<&Server> {
        let all = || self.profiles.iter().flat_map(|p| &p.servers);
        all()
            .filter(|s| s.ping.is_some_and(|ms| ms >= 0))
            .min_by_key(|s| s.ping)
            .or_else(|| all().next())
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn upsert(&mut self, profile: Profile) {
        if self.selected_id.is_none() {
            self.selected_id = if profile.restricted {
                Some(AUTO_ID.into())
            } else {
                profile.servers.first().map(|s| s.id.clone())
            };
        }
        match self.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(slot) => *slot = profile,
            None => self.profiles.push(profile),
        }
    }

    pub fn remove_profile(&mut self, id: &str) {
        self.profiles.retain(|p| p.id != id);
    }

    /// A group of keys disappears with its last server; a subscription stays.
    pub fn remove_server(&mut self, id: &str) {
        for profile in self.profiles.iter_mut().filter(|p| !p.restricted) {
            profile.servers.retain(|s| s.id != id);
        }
        self.profiles.retain(|p| p.url.is_some() || !p.servers.is_empty());
    }

    pub fn set_pings(&mut self, pings: &BTreeMap<String, i64>) {
        for server in self.profiles.iter_mut().flat_map(|p| &mut p.servers) {
            if let Some(ms) = pings.get(&server.id) {
                server.ping = Some(*ms);
            }
        }
    }

    /// The state as the window may see it: no device tokens, and nothing of a restricted
    /// profile's servers, its address or its Telegram proxies.
    pub fn view(&self) -> Value {
        let selected = match self.selection() {
            Selection::Auto if self.profiles.is_empty() => Value::Null,
            Selection::Auto => AUTO_ID.into(),
            Selection::Pinned(server) => server.id.clone().into(),
        };
        let profiles: Vec<Value> = self.profiles.iter().map(profile_view).collect();
        json!({"profiles": profiles, "selectedId": selected, "settings": self.settings})
    }

    fn to_json(&self) -> Value {
        json!({"profiles": self.profiles, "selectedId": self.selected_id, "settings": self.settings})
    }

    /// Reads what can be read; the flag tells that something could not.
    fn from_json(raw: &str) -> (Self, bool) {
        let Ok(Value::Object(mut saved)) = serde_json::from_str(raw) else {
            return (Self::default(), true);
        };
        let mut damaged = false;
        let mut state = Self::default();
        if let Some(Value::Array(profiles)) = saved.remove("profiles") {
            for value in profiles {
                let (profile, bad) = read_profile(value);
                damaged |= bad;
                state.profiles.extend(profile);
            }
        }
        state.selected_id = saved.remove("selectedId").and_then(|v| v.as_str().map(Into::into));
        if let Some(Value::Object(settings)) = saved.remove("settings") {
            let (settings, bad) = salvage(Map::new(), settings);
            damaged |= bad;
            state.settings = settings.unwrap_or_default();
        }
        (state, damaged)
    }
}

/// Reads a record key by key on top of the ones it cannot do without, leaving out the keys that
/// cannot be read; the flag tells that there were some.
fn salvage<T: DeserializeOwned>(needed: Map<String, Value>, rest: Map<String, Value>) -> (Option<T>, bool) {
    let (mut good, mut damaged) = (needed, false);
    for (key, value) in rest {
        let mut next = good.clone();
        next.insert(key, value);
        match serde_json::from_value::<T>(next.clone().into()) {
            Ok(_) => good = next,
            Err(_) => damaged = true,
        }
    }
    (serde_json::from_value(good.into()).ok(), damaged)
}

fn read_profile(value: Value) -> (Option<Profile>, bool) {
    if let Ok(profile) = serde_json::from_value(value.clone()) {
        return (Some(profile), false);
    }
    let Value::Object(mut fields) = value else {
        return (None, true);
    };
    if let Some(Value::Array(servers)) = fields.get_mut("servers") {
        servers.retain(|s| serde_json::from_value::<Server>(s.clone()).is_ok());
    }
    let needed = ["id", "name"]
        .into_iter()
        .filter_map(|k| fields.remove_entry(k))
        .collect();
    (salvage(needed, fields).0, true)
}

fn profile_view(profile: &Profile) -> Value {
    let mut shown = Profile {
        account: None,
        other: Map::new(),
        ..profile.clone()
    };
    if profile.restricted {
        shown.servers.clear();
        shown.telegram.clear();
        shown.url = None;
    }
    let mut view = json!(shown);
    if let Some(account) = &profile.account {
        view["account"] = json!({"base": account.base, "login": account.login, "expired": account.expired});
    }
    if profile.restricted {
        view["connectable"] = (!profile.servers.is_empty()).into();
    }
    view
}

struct Inner {
    state: State,
    /// Every key of the file, so keys of other parts and other versions survive.
    items: Map<String, Value>,
}

pub struct Store {
    path: PathBuf,
    inner: Mutex<Inner>,
    changed: watch::Sender<u64>,
}

impl Store {
    /// Opens the store; a file that cannot be read in full is kept next to it as `.broken`.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let raw = match std::fs::read(&path) {
            Ok(raw) => Some(raw),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        let (mut items, mut state, mut damaged) = (Map::new(), State::default(), false);
        if let Some(raw) = &raw {
            match serde_json::from_slice(raw) {
                Ok(Value::Object(map)) => items = map,
                _ => damaged = true,
            }
        }
        if let Some(saved) = items.get(KEY).and_then(Value::as_str) {
            let (read, bad) = State::from_json(saved);
            (state, damaged) = (read, damaged || bad);
        }
        if damaged {
            std::fs::copy(&path, path.with_added_extension("broken"))?;
        }
        Ok(Self {
            path,
            inner: Mutex::new(Inner { state, items }),
            changed: watch::channel(0).0,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nothing saved yet: the app speaks the device's language, given as `ru-RU` or `ru_RU.UTF-8`.
    pub fn start_in(&self, device: &str) {
        let mut inner = self.lock();
        if !inner.items.contains_key(KEY) {
            let russian = device
                .split(['-', '_', '.'])
                .next()
                .is_some_and(|l| l.eq_ignore_ascii_case("ru"));
            inner.state.settings.language = if russian { "ru" } else { "en" }.into();
        }
    }

    pub fn get(&self) -> State {
        self.lock().state.clone()
    }

    /// Changes the state and saves it; a failed save leaves the state as it was.
    pub fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> Result<T> {
        let mut inner = self.lock();
        let mut next = inner.state.clone();
        let out = change(&mut next);
        if next == inner.state {
            return Ok(out);
        }
        let mut items = inner.items.clone();
        items.insert(KEY.into(), next.to_json().to_string().into());
        save(&self.path, &items)?;
        *inner = Inner { state: next, items };
        drop(inner);
        self.changed.send_modify(|n| *n += 1);
        Ok(out)
    }

    /// Wakes after every change of the state.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    pub fn item(&self, key: &str) -> Option<String> {
        self.lock().items.get(key)?.as_str().map(Into::into)
    }

    pub fn set_item(&self, key: &str, value: Option<&str>) -> Result<()> {
        let mut inner = self.lock();
        let mut items = inner.items.clone();
        match value {
            Some(value) => items.insert(key.into(), value.into()),
            None => items.remove(key),
        };
        save(&self.path, &items)?;
        inner.items = items;
        Ok(())
    }
}

/// Writes next to the file and renames, so a crash leaves either the old file or the new one.
pub fn save(path: &Path, items: &Map<String, Value>) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_added_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(Value::Object(items.clone()).to_string().as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// A short unique id, like the ones earlier versions made.
pub fn new_id() -> String {
    let mut time = crate::now_ms() as u64;
    let mut id = String::new();
    while time > 0 {
        id.insert(0, char::from_digit((time % 36) as u32, 36).unwrap_or('0'));
        time /= 36;
    }
    id.extend(
        std::iter::repeat_with(fastrand::alphanumeric)
            .take(8)
            .map(|c| c.to_ascii_lowercase()),
    );
    id
}
