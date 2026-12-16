//! Kotlin's way into the app: `init` once per process, then `call` from any background thread.
#![allow(unsafe_code)]

pub mod phone;
pub mod start;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use app_core::error::{AppError, Result};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jstring;
use jni::{JNIEnv, JavaVM};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use crate::phone::Android;
use crate::start::{App, Setup};

struct Running {
    app: Arc<App>,
    runtime: Runtime,
}

static RUNNING: OnceLock<Running> = OnceLock::new();

/// The Kotlin object that answers questions and takes events.
struct Host {
    vm: JavaVM,
    object: GlobalRef,
}

fn java(err: impl std::fmt::Display) -> AppError {
    AppError::other(format!("JNI: {err}"))
}

impl Android for Host {
    fn ask(&self, question: &str, args: &str) -> Result<String> {
        let mut env = self.vm.attach_current_thread().map_err(java)?;
        let (question, args) = (
            env.new_string(question).map_err(java)?,
            env.new_string(args).map_err(java)?,
        );
        let answer = env.call_method(
            &self.object,
            "ask",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&question), JValue::Object(&args)],
        );
        // Kotlin answers instead of throwing; an exception left pending would end the process.
        if env.exception_check().unwrap_or(true) {
            let _ = env.exception_clear();
        }
        let answer = JString::from(answer.and_then(|a| a.l()).map_err(java)?);
        Ok(env.get_string(&answer).map_err(java)?.into())
    }

    fn event(&self, name: &str, data: &str) {
        let send = || -> jni::errors::Result<()> {
            let mut env = self.vm.attach_current_thread()?;
            let (name, data) = (env.new_string(name)?, env.new_string(data)?);
            let sent = env.call_method(
                &self.object,
                "event",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&name), JValue::Object(&data)],
            );
            if env.exception_check()? {
                env.exception_clear()?;
            }
            sent.map(drop)
        };
        let _ = send();
    }
}

/// Runs the body and turns its result into an answer for Kotlin; a panic must not cross JNI.
fn answer(mut env: JNIEnv, body: impl FnOnce(&mut JNIEnv) -> Result<Value>) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| body(&mut env)));
    let result = result.unwrap_or_else(|_| Err(AppError::other("the app's core failed")));
    let text = match result {
        Ok(value) => json!({"ok": value}),
        Err(err) => json!({"error": err}),
    };
    env.new_string(text.to_string())
        .map_or(std::ptr::null_mut(), JString::into_raw)
}

fn text(env: &mut JNIEnv, value: &JString) -> Result<String> {
    Ok(env.get_string(value).map_err(java)?.into())
}

/// `RustCore.init(host, setup)`: opens the saved state. Called again, it changes nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_we1bschatten_xrayvpn_RustCore_init<'a>(
    env: JNIEnv<'a>,
    _class: JClass<'a>,
    host: JObject<'a>,
    setup: JString<'a>,
) -> jstring {
    answer(env, |env| {
        if RUNNING.get().is_some() {
            return Ok(Value::Null);
        }
        let setup: Setup = serde_json::from_str(&text(env, &setup)?).map_err(AppError::other)?;
        let host = Host {
            vm: env.get_java_vm().map_err(java)?,
            object: env.new_global_ref(host).map_err(java)?,
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("we1ssconnect")
            .enable_all()
            .build()?;
        let app = runtime.block_on(start::open(Arc::new(host), setup))?;
        let _ = RUNNING.set(Running { app, runtime });
        Ok(Value::Null)
    })
}

/// `RustCore.call(command, args)`: a command of the screens; blocks until its answer.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_we1bschatten_xrayvpn_RustCore_call<'a>(
    env: JNIEnv<'a>,
    _class: JClass<'a>,
    command: JString<'a>,
    args: JString<'a>,
) -> jstring {
    answer(env, |env| {
        let running = RUNNING.get().ok_or_else(|| AppError::other("the app did not start"))?;
        let args = serde_json::from_str(&text(env, &args)?).map_err(AppError::other)?;
        let command = text(env, &command)?;
        running.runtime.block_on(running.app.call(&command, args))
    })
}
