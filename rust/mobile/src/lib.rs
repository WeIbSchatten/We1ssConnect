//! The native app's way into the logic: `init` once per process, then `call` from any background
//! thread. Answers are JSON: {"ok": value} or {"error": {code, message, retryAfter}}.

#[cfg(not(target_os = "ios"))]
mod android;
#[cfg(target_vendor = "apple")]
pub mod ios;
pub mod phone;
pub mod start;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use app_core::error::{AppError, Result};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use crate::phone::Native;
use crate::start::App;

struct Running {
    app: Arc<App>,
    runtime: Runtime,
}

static RUNNING: OnceLock<Running> = OnceLock::new();

/// Turns a result into an answer; a panic must not cross into the other language.
fn answer(body: impl FnOnce() -> Result<Value>) -> String {
    let result = catch_unwind(AssertUnwindSafe(body));
    let result = result.unwrap_or_else(|_| Err(AppError::other("the app's core failed")));
    match result {
        Ok(value) => json!({"ok": value}),
        Err(err) => json!({"error": err}),
    }
    .to_string()
}

/// Opens the saved state. Called again, it changes nothing.
fn init(native: impl FnOnce() -> Result<Arc<dyn Native>>, setup: &str) -> Result<Value> {
    if RUNNING.get().is_some() {
        return Ok(Value::Null);
    }
    let setup = serde_json::from_str(setup).map_err(AppError::other)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("we1ssconnect")
        .enable_all()
        .build()?;
    let app = runtime.block_on(start::open(native()?, setup))?;
    let _ = RUNNING.set(Running { app, runtime });
    Ok(Value::Null)
}

/// A command of the screens; blocks until its answer.
fn call(command: &str, args: &str) -> Result<Value> {
    let running = RUNNING.get().ok_or_else(|| AppError::other("the app did not start"))?;
    let args = serde_json::from_str(args).map_err(AppError::other)?;
    running.runtime.block_on(running.app.call(command, args))
}
