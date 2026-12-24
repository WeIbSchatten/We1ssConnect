package com.we1bschatten.xrayvpn

import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.Build
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.File
import java.util.concurrent.CopyOnWriteArraySet

/** What the logic in Rust needs from Android: the VPN service, Xray and the system's prompts. */
class AppHost private constructor(private val context: Context) {
  companion object {
    private const val PREFS = "we1ssconnect"
    private var started: AppHost? = null

    /** Events for the screens: a name and its data as JSON. */
    val listeners = CopyOnWriteArraySet<(String, String) -> Unit>()

    /** Shows the system's VPN prompt and waits for the answer; set while the app is open. */
    @Volatile var askForVpn: ((Intent) -> Boolean)? = null

    fun updates(context: Context) = File(context.cacheDir, "updates")

    /** Opens the app's data once per process; the screens may come and go. */
    @Synchronized
    fun start(context: Context) {
      if (started != null) return
      val app = context.applicationContext
      val host = AppHost(app)
      val device = JSONObject()
        .put("name", Build.MODEL ?: "Android")
        .put("abi", Build.SUPPORTED_ABIS.firstOrNull() ?: "arm64-v8a")
        .put("updates", updates(app).absolutePath)
        .put("language", java.util.Locale.getDefault().toLanguageTag())
      val setup = JSONObject()
        .put("data", File(app.filesDir, "app").absolutePath)
        .put("geo", XrayVpnService.geoDir(app).absolutePath)
        .put("version", app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: "0.0.0")
        .put("device", device)
      val answer = JSONObject(RustCore.init(host, setup.toString()))
      val error = answer.optJSONObject("error")
      if (error == null) started = host
      else AppLog.write(app, "the data did not open: " + error.optString("message"))
    }
  }

  /** Called from Rust on its own threads. Never throws: the answer carries the error. */
  @Suppress("unused")
  fun ask(question: String, args: String): String = try {
    val value = answer(question, JSONTokener(args).nextValue() as? JSONObject ?: JSONObject())
    JSONObject().put("ok", value ?: JSONObject.NULL).toString()
  } catch (e: Throwable) {
    // Xray's message about a link can quote the key in it.
    val unreadable = question == "convert"
    val message = if (unreadable) "no servers found" else e.message ?: e.toString()
    AppLog.write(context, "$question failed: $message")
    val error = JSONObject().put("code", if (unreadable) "no_servers" else "core").put("message", message)
    JSONObject().put("error", error).toString()
  }

  @Suppress("unused")
  fun event(name: String, data: String) = listeners.forEach { it(name, data) }

  private fun answer(question: String, args: JSONObject): Any? = when (question) {
    "status" -> JSONObject()
      .put("state", XrayVpnService.state.name.lowercase())
      .put("error", XrayVpnService.lastError ?: JSONObject.NULL)
    "allow_vpn" -> VpnService.prepare(context).let { it == null || askForVpn?.invoke(it) == true }
    "start" -> {
      val (request, title) = XrayVpnService.Request.fromJson(args.toString())
      XrayVpnService.start(context, request, title)
      null
    }
    "stop" -> {
      XrayVpnService.stop(context)
      null
    }
    "set_target" -> XrayVpnService.setTarget(context, args.getString("target"), args.getString("title"))
    "forget_connection" -> {
      XrayVpnService.forgetRequest(context)
      null
    }
    "set_kill_switch" -> {
      XrayVpnService.setKillSwitch(context, args.getBoolean("on"))
      null
    }
    "traffic" -> JSONObject(XrayCore.traffic())
    "observation" -> JSONArray(XrayCore.observation())
    "balancer_target" -> XrayCore.balancerTarget(XrayVpnService.BALANCER)
    "fetch" -> XrayCore.httpGet(args.getString("url"), "", args.getInt("ms"))
    "server_pings" -> JSONArray(ServerPing.measure(args.getJSONArray("targets"), args.getInt("ms")))
    "xray_version" -> XrayCore.version()
    "convert" -> JSONObject(XrayCore.convertShareLinks(args.getString("text")))
    "share_links" -> XrayCore.shareLinks(args.getString("config"))
    "ping" -> {
      val configs = args.getJSONArray("configs")
      val list = (0 until configs.length()).map { configs.getString(it) }
      JSONArray(XrayCore.ping(list, args.getString("url"), args.getInt("seconds")))
    }
    "install" -> {
      install(File(args.getString("file")))
      null
    }
    "old_data" -> JSONObject(prefs().all.filterValues { it is String })
    "forget_old_data" -> {
      if (prefs().contains("state.v1")) prefs().edit().remove("state.v1").remove("geo.source").commit()
      null
    }
    else -> throw IllegalArgumentException("no such question: $question")
  }

  /** Opens the system's installer for a downloaded APK. */
  private fun install(apk: File) {
    val uri = FileProvider.getUriForFile(context, context.packageName + ".xrayvpn.files", apk)
    val intent = Intent(Intent.ACTION_VIEW)
      .setDataAndType(uri, "application/vnd.android.package-archive")
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
  }

  private fun prefs() = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
}
