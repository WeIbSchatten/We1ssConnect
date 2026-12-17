//! Kotlin's side: JNI.
#![allow(unsafe_code)]

use std::sync::Arc;

use app_core::error::{AppError, Result};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jstring;
use jni::{JNIEnv, JavaVM};

use crate::phone::Native;

/// The Kotlin object that answers questions and takes events.
struct Host {
    vm: JavaVM,
    object: GlobalRef,
}

fn java(err: impl std::fmt::Display) -> AppError {
    AppError::other(format!("JNI: {err}"))
}

impl Native for Host {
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

fn text(env: &mut JNIEnv, value: &JString) -> Result<String> {
    Ok(env.get_string(value).map_err(java)?.into())
}

fn give(env: &JNIEnv, answer: String) -> jstring {
    env.new_string(answer).map_or(std::ptr::null_mut(), JString::into_raw)
}

/// `RustCore.init(host, setup)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_we1bschatten_xrayvpn_RustCore_init<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    host: JObject<'a>,
    setup: JString<'a>,
) -> jstring {
    let answer = crate::answer(|| {
        let setup = text(&mut env, &setup)?;
        let native = || {
            let host = Host {
                vm: env.get_java_vm().map_err(java)?,
                object: env.new_global_ref(host).map_err(java)?,
            };
            Ok(Arc::new(host) as Arc<dyn Native>)
        };
        crate::init(native, &setup)
    });
    give(&env, answer)
}

/// `RustCore.call(command, args)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_we1bschatten_xrayvpn_RustCore_call<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    command: JString<'a>,
    args: JString<'a>,
) -> jstring {
    let answer = crate::answer(|| {
        let (command, args) = (text(&mut env, &command)?, text(&mut env, &args)?);
        crate::call(&command, &args)
    });
    give(&env, answer)
}
