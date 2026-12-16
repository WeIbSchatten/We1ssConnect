package com.we1bschatten.xrayvpn

/**
 * The app's logic (rust/mobile). Answers are {"ok": value} or {"error": {code, message, retryAfter}};
 * [call] blocks until the answer, so it never runs on the main thread.
 */
object RustCore {
  init {
    System.loadLibrary("we1ssconnect")
  }

  @JvmStatic external fun init(host: Any, setup: String): String

  @JvmStatic external fun call(command: String, args: String): String
}
