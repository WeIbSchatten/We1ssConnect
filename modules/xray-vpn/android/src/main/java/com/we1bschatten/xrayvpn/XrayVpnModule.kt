package com.we1bschatten.xrayvpn

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.content.FileProvider
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
import android.util.Base64
import java.io.ByteArrayOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import org.json.JSONObject
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class XrayVpnModule : Module() {
  private val context: Context
    get() = appContext.reactContext ?: throw CodedException("ERR_NO_CONTEXT", "React context is gone", null)

  /** Outlives the React context, which a change of language replaces while commands still run. */
  private lateinit var application: Context

  /** Commands wait for the network or for the user, so each has a thread of its own. */
  private val commands = Executors.newCachedThreadPool()
  private var vpnAnswer: CompletableFuture<Boolean>? = null

  private val forward: (String, String) -> Unit = { name, data ->
    sendEvent("onEvent", mapOf("name" to name, "data" to data))
  }

  private val statusListener: (XrayVpnService.State, String?) -> Unit = { state, error ->
    val status = JSONObject().put("state", state.name.lowercase()).put("error", error ?: JSONObject.NULL)
    forward("status", status.toString())
  }

  override fun definition() = ModuleDefinition {
    Name("XrayVpn")

    // {name, data}: what Rust tells the screens, with the data as JSON.
    Events("onEvent")

    OnCreate {
      application = context.applicationContext
      AppLog.catchCrashes(application)
      AppHost.start(application)
      AppHost.listeners.add(forward)
      XrayVpnService.addListener(statusListener)
      AppHost.askForVpn = ::askForVpn
    }
    OnDestroy {
      AppHost.askForVpn = null
      vpnAnswer?.complete(false)
      XrayVpnService.removeListener(statusListener)
      AppHost.listeners.remove(forward)
      commands.shutdown()
    }

    // What the screens draw first, before any answer could come back.
    Function("snapshot") { RustCore.call("snapshot", "null") }

    AsyncFunction("call") { command: String, args: String, promise: Promise ->
      commands.execute {
        val answer = RustCore.call(command, args)
        if (answer.startsWith("{\"error\"")) {
          val error = JSONObject(answer).getJSONObject("error")
          AppLog.write(application, "$command: " + error.optString("code") + " " + error.optString("message"))
        }
        promise.resolve(answer)
      }
    }

    OnActivityResult { _, payload ->
      if (payload.requestCode == VPN_REQUEST_CODE) vpnAnswer?.complete(payload.resultCode == Activity.RESULT_OK)
    }

    // Hands the log to an app of the user's choice.
    Function("shareLog") {
      val version = context.packageManager.getPackageInfo(context.packageName, 0).versionName
      val about = "We1ssConnect $version, Android ${Build.VERSION.RELEASE}, ${Build.MANUFACTURER} ${Build.MODEL}, ${Build.SUPPORTED_ABIS.firstOrNull()}"
      val uri = FileProvider.getUriForFile(context, context.packageName + ".xrayvpn.files", AppLog.export(context, about))
      val send = Intent(Intent.ACTION_SEND)
        .setType("text/plain")
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    // Many vendors stop background apps unless battery optimization is off for them.
    Function("backgroundAllowed") {
      (context.getSystemService(Context.POWER_SERVICE) as PowerManager).isIgnoringBatteryOptimizations(context.packageName)
    }

    Function("allowBackground") {
      val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + context.packageName))
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      try {
        context.startActivity(intent)
      } catch (_: Exception) {
        // Some vendors drop the direct prompt; the app list still opens.
        context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
      }
    }

    Function("openVpnSettings") {
      context.startActivity(Intent(Settings.ACTION_VPN_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    // Apps that can be routed one by one: everything with a launcher entry or INTERNET.
    AsyncFunction("installedApps") {
      val pm = context.packageManager
      pm.getInstalledApplications(PackageManager.GET_META_DATA)
        .filter { it.packageName != context.packageName }
        .filter {
          pm.getLaunchIntentForPackage(it.packageName) != null ||
            pm.checkPermission(android.Manifest.permission.INTERNET, it.packageName) == PackageManager.PERMISSION_GRANTED
        }
        .map {
          mapOf(
            "id" to it.packageName,
            "name" to pm.getApplicationLabel(it).toString(),
            "system" to ((it.flags and ApplicationInfo.FLAG_SYSTEM) != 0),
          )
        }
        .sortedBy { (it["name"] as String).lowercase() }
    }

    // A small PNG data URI of the app's icon, or null.
    AsyncFunction("appIcon") { packageName: String ->
      try {
        val drawable = context.packageManager.getApplicationIcon(packageName)
        val size = 96
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, size, size)
        drawable.draw(canvas)
        val out = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
        "data:image/png;base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
      } catch (_: Exception) {
        null
      }
    }

    // The notification and the tile are drawn without the app and read this.
    Function("setLanguage") { language: String ->
      context.getSharedPreferences("we1ssconnect", Context.MODE_PRIVATE).edit().putString("native.language", language).apply()
    }
  }

  /** Called from a background thread, which waits here while the user decides. */
  private fun askForVpn(prompt: Intent): Boolean {
    val activity = appContext.currentActivity ?: return false
    val answer = CompletableFuture<Boolean>()
    vpnAnswer?.complete(false)
    vpnAnswer = answer
    activity.runOnUiThread { activity.startActivityForResult(prompt, VPN_REQUEST_CODE) }
    return answer.get()
  }

  companion object {
    private const val VPN_REQUEST_CODE = 0x5650
  }
}
