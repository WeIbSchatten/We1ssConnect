//! Swift's side: a C interface, declared in modules/xray-vpn/ios/rust/We1ssRust.h.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::sync::Arc;

use app_core::error::{AppError, Result};

use crate::phone::Native;

/// Answers with a string that Swift allocated with `strdup`.
pub type Ask = extern "C" fn(question: *const c_char, args: *const c_char) -> *mut c_char;
pub type Event = extern "C" fn(name: *const c_char, data: *const c_char);

struct Swift {
    ask: Ask,
    event: Event,
}

fn c_string(text: &str) -> CString {
    // JSON escapes a zero byte, so there is none to cut the text.
    CString::new(text).unwrap_or_default()
}

impl Native for Swift {
    fn ask(&self, question: &str, args: &str) -> Result<String> {
        let (question, args) = (c_string(question), c_string(args));
        let answer = (self.ask)(question.as_ptr(), args.as_ptr());
        if answer.is_null() {
            return Err(AppError::other("no answer"));
        }
        // SAFETY: Swift hands over a zero-terminated string from strdup, freed here once.
        unsafe {
            let text = CStr::from_ptr(answer).to_string_lossy().into_owned();
            libc::free(answer.cast());
            Ok(text)
        }
    }

    fn event(&self, name: &str, data: &str) {
        let (name, data) = (c_string(name), c_string(data));
        (self.event)(name.as_ptr(), data.as_ptr());
    }
}

/// # Safety
/// `text` is a zero-terminated string that lives as long as the call.
unsafe fn read(text: *const c_char) -> String {
    // SAFETY: as promised above.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// Opens the app's data; the answer goes back with `we1ss_free`.
///
/// # Safety
/// `setup` is a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn we1ss_init(ask: Ask, event: Event, setup: *const c_char) -> *mut c_char {
    // SAFETY: the caller's promise.
    let setup = unsafe { read(setup) };
    let native = || Ok(Arc::new(Swift { ask, event }) as Arc<dyn Native>);
    c_string(&crate::answer(|| crate::init(native, &setup))).into_raw()
}

/// A command of the screens; blocks, so never on the main thread.
///
/// # Safety
/// Both arguments are zero-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn we1ss_call(command: *const c_char, args: *const c_char) -> *mut c_char {
    // SAFETY: the caller's promise.
    let (command, args) = unsafe { (read(command), read(args)) };
    c_string(&crate::answer(|| crate::call(&command, &args))).into_raw()
}

/// # Safety
/// `answer` came from a function of this file and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn we1ss_free(answer: *mut c_char) {
    if !answer.is_null() {
        // SAFETY: the caller's promise.
        drop(unsafe { CString::from_raw(answer) });
    }
}
