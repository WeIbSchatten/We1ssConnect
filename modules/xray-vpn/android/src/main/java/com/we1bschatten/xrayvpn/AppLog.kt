package com.we1bschatten.xrayvpn

import android.content.Context
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** A short log the user can send when something fails. It names no servers, keys or addresses. */
object AppLog {
  private const val LIMIT = 128 * 1024L

  // Ids and keys are long runs of letters and digits; hosts, IP addresses and app names have dots.
  private val SECRETS = listOf(
    Regex("""\b[a-z][a-z0-9+.-]*://\S+""", RegexOption.IGNORE_CASE),
    Regex("""\[?[0-9a-f]{0,4}(:[0-9a-f]{0,4}){3,}]?(:\d+)?""", RegexOption.IGNORE_CASE),
    Regex("""\[?[0-9a-f]{1,4}::[0-9a-f]{0,4}]?(:\d+)?""", RegexOption.IGNORE_CASE),
    Regex("""[0-9a-f]{8}-[0-9a-f-]{27}""", RegexOption.IGNORE_CASE),
    Regex("""[\p{L}\d_-]+(\.[\p{L}\d_-]+)+(:\d+)?"""),
    Regex("""[A-Za-z0-9+/_=-]{20,}"""),
    Regex("""\b[\w-]+:\d{2,5}\b"""),
    Regex("""\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{6,16}\b""", RegexOption.IGNORE_CASE),
  )

  fun clean(text: String): String = SECRETS.fold(text) { out, secret -> secret.replace(out, "…") }

  private fun file(context: Context) = File(context.filesDir, "log.txt")

  @Synchronized
  fun write(context: Context, text: String) = append(context, clean(text).take(400))

  private fun append(context: Context, text: String) {
    try {
      val log = file(context)
      if (log.length() > LIMIT) log.writeText(log.readText().takeLast((LIMIT / 2).toInt()))
      val time = SimpleDateFormat("MM-dd HH:mm:ss", Locale.US).format(Date())
      log.appendText("$time $text\n")
    } catch (_: Exception) {
      // A log that cannot be written must not break what it reports.
    }
  }

  /** Records a crash before the system ends the app: where it happened, without its data. */
  fun catchCrashes(context: Context) {
    val next = Thread.getDefaultUncaughtExceptionHandler()
    if (next is Recorder) return
    Thread.setDefaultUncaughtExceptionHandler(Recorder(context, next))
  }

  private class Recorder(val context: Context, val next: Thread.UncaughtExceptionHandler?) :
    Thread.UncaughtExceptionHandler {
    override fun uncaughtException(thread: Thread, error: Throwable) {
      var cause: Throwable? = error
      while (cause != null) {
        append(context, "crash ${cause.javaClass.simpleName}: ${clean(cause.message ?: "").take(400)}")
        cause.stackTrace.take(12).forEach { append(context, "  ${it.className}.${it.methodName}:${it.lineNumber}") }
        cause = cause.cause
      }
      next?.uncaughtException(thread, error)
    }
  }

  /** A copy for another app to read, with the version and the phone on top. */
  @Synchronized
  fun export(context: Context, about: String): File {
    val dir = File(context.cacheDir, "logs").apply { mkdirs() }
    val log = file(context)
    return File(dir, "we1ssconnect-log.txt").apply { writeText(about + "\n\n" + if (log.exists()) log.readText() else "") }
  }
}
