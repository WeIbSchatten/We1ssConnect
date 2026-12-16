package com.we1bschatten.xrayvpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

// Owns the TUN interface and the Xray instance. Xray reads packets straight from
// the TUN through its own "tun" inbound, so there is no separate tun2socks layer.
class XrayVpnService : VpnService() {
  /** BLOCKED: the kill switch holds the TUN while the server or the core is not working. */
  enum class State { DISCONNECTED, CONNECTING, CONNECTED, BLOCKED, ERROR }

  /** What to start; handed over in [pending] right before ACTION_START. */
  class Request(
    val config: String,
    /** Server outbound tag to pin, or "" to let the balancer pick by delay. */
    val target: String,
    /** "all", "include" (only [apps] use the VPN) or "exclude" ([apps] bypass it). */
    val appMode: String,
    val apps: List<String>,
    val killSwitch: Boolean = false,
  ) {
    fun withKillSwitch(on: Boolean) = Request(config, target, appMode, apps, on)

    fun withTarget(tag: String) = Request(config, tag, appMode, apps, killSwitch)

    fun toJson(title: String): String = JSONObject()
      .put("config", config)
      .put("target", target)
      .put("appMode", appMode)
      .put("apps", JSONArray(apps))
      .put("killSwitch", killSwitch)
      .put("title", title)
      .toString()

    companion object {
      fun fromJson(json: String): Pair<Request, String> {
        val o = JSONObject(json)
        val apps = o.optJSONArray("apps") ?: JSONArray()
        val request = Request(
          o.getString("config"),
          o.optString("target"),
          o.optString("appMode", "all"),
          (0 until apps.length()).map { apps.getString(it) },
          o.optBoolean("killSwitch", false),
        )
        return request to o.optString("title", "We1ssConnect")
      }
    }
  }

  companion object {
    private const val TAG = "We1ssConnect"
    private const val CHANNEL_ID = "vpn"
    private const val NOTIFICATION_ID = 1
    const val ACTION_START = "com.we1bschatten.xrayvpn.START"
    const val ACTION_STOP = "com.we1bschatten.xrayvpn.STOP"
    const val ACTION_KILL_SWITCH = "com.we1bschatten.xrayvpn.KILL_SWITCH"
    const val EXTRA_TITLE = "title"
    const val EXTRA_ON = "on"

    /** The shared code's PING_URL; the kill switch probe asks it through the tunnel. */
    private const val PING_URL = "https://www.gstatic.com/generate_204"
    private const val PROBE_SECONDS = 5L

    // Addresses of the TUN interface; DNS_ADDRESS is answered by Xray's DNS outbound.
    private const val TUN_ADDRESS4 = "172.19.0.1"
    private const val TUN_ADDRESS6 = "fdfe:dcba:9876::1"
    private const val DNS_ADDRESS = "172.19.0.2"
    private const val MTU = 1500

    /** Balancer the config routes through; servers are pinned on it without a restart. */
    const val BALANCER = "main"

    private const val PREFS = "we1ssconnect"
    private const val LAST_REQUEST = "native.lastRequest"
    /** "ru" or "en", written by the app so notifications speak its language. */
    private const val LANGUAGE = "native.language"

    /** Where geoip.dat and geosite.dat for the routing presets live. */
    fun geoDir(context: Context): File = File(context.filesDir, "geo")

    /** The last started connection, so the quick settings tile can start it again. */
    fun lastRequest(context: Context): Pair<Request, String>? {
      val json = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LAST_REQUEST, null) ?: return null
      return try {
        Request.fromJson(json)
      } catch (_: Exception) {
        null
      }
    }

    @Volatile var pending: Request? = null

    @Volatile var state: State = State.DISCONNECTED
      private set
    @Volatile var lastError: String? = null
      private set
    @Volatile var title: String? = null
      private set

    private val listeners = mutableSetOf<(State, String?) -> Unit>()

    fun addListener(listener: (State, String?) -> Unit) = synchronized(listeners) { listeners.add(listener) }
    fun removeListener(listener: (State, String?) -> Unit) = synchronized(listeners) { listeners.remove(listener) }

    private fun publish(next: State, error: String? = null) {
      state = next
      lastError = error
      val snapshot = synchronized(listeners) { listeners.toList() }
      snapshot.forEach { it(next, error) }
    }

    fun start(context: Context, request: Request, title: String) {
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .edit().putString(LAST_REQUEST, request.toJson(title)).apply()
      pending = request
      val intent = Intent(context, XrayVpnService::class.java)
        .setAction(ACTION_START)
        .putExtra(EXTRA_TITLE, title)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) context.startForegroundService(intent)
      else context.startService(intent)
    }

    fun stop(context: Context) {
      context.startService(Intent(context, XrayVpnService::class.java).setAction(ACTION_STOP))
    }

    /**
     * Pins a server of the running Xray, "" lets the balancer pick again. Also remembered for a
     * restart of the core and for the tile. False when no Xray runs to pin it on.
     */
    fun setTarget(context: Context, target: String, title: String): Boolean {
      if (running?.retarget(target, title) != true) return false
      lastRequest(context)?.let { (request, _) ->
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
          .edit().putString(LAST_REQUEST, request.withTarget(target).toJson(title)).apply()
      }
      return true
    }

    /** A server or a profile was removed: the tile must not connect with it. */
    fun forgetRequest(context: Context) {
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove(LAST_REQUEST).apply()
    }

    @Volatile private var running: XrayVpnService? = null

    /** Also remembered for the next start from the tile or Always-on. */
    fun setKillSwitch(context: Context, on: Boolean) {
      val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
      lastRequest(context)?.let { (request, title) ->
        prefs.edit().putString(LAST_REQUEST, request.withKillSwitch(on).toJson(title)).apply()
      }
      if (state == State.DISCONNECTED || state == State.ERROR) return
      context.startService(Intent(context, XrayVpnService::class.java).setAction(ACTION_KILL_SWITCH).putExtra(EXTRA_ON, on))
    }
  }

  private var tun: ParcelFileDescriptor? = null
  private var current: Request? = null
  private var attempts = 0
  // One thread for starts, retries and probes, so they never overlap.
  private val worker: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor()
  private var retry: ScheduledFuture<*>? = null
  private var probe: ScheduledFuture<*>? = null

  override fun onCreate() {
    super.onCreate()
    running = this
    AppLog.catchCrashes(applicationContext)
  }

  /** Under the lock, so a restart of the core meanwhile cannot pin the old server again. */
  @Synchronized
  private fun retarget(target: String, name: String): Boolean {
    if (!XrayCore.isRunning()) return false
    XrayCore.setBalancerTarget(BALANCER, target)
    current = current?.withTarget(target)
    title = name
    showNotification()
    return true
  }

  private fun publish(next: State, error: String? = null) {
    AppLog.write(this, "VPN " + next.name.lowercase() + (error?.let { ": $it" } ?: ""))
    Companion.publish(next, error)
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_STOP -> {
        shutdown()
        return START_NOT_STICKY
      }
      ACTION_START -> {
        title = intent.getStringExtra(EXTRA_TITLE)
        showNotification()
        val request = pending
        pending = null
        if (request == null) {
          fail("no config to start")
        } else {
          // Starting Xray resolves and dials, so keep it off the main thread.
          worker.execute { connect(request) }
        }
      }
      ACTION_KILL_SWITCH -> {
        val on = intent.getBooleanExtra(EXTRA_ON, false)
        worker.execute { applyKillSwitch(on) }
      }
      // A null intent is the system restarting us after it killed the process (START_STICKY);
      // SERVICE_INTERFACE is "Always-on VPN". Both bring the last connection back.
      null, VpnService.SERVICE_INTERFACE -> {
        val last = lastRequest(this)
        if (last == null) {
          stopSelf()
          return START_NOT_STICKY
        }
        title = last.second
        showNotification()
        worker.execute { connect(last.first) }
      }
    }
    return START_STICKY
  }

  @Synchronized
  private fun connect(request: Request) {
    current = request
    cancelRetry()
    stopProbe()
    publish(State.CONNECTING)
    // The old TUN stays until the new one carries traffic: a switch never lets packets go direct.
    val old = tun
    try {
      stopCore()
      val builder = Builder()
        .setSession(title ?: "We1ssConnect")
        .setMtu(MTU)
        .addAddress(TUN_ADDRESS4, 30)
        .addRoute("0.0.0.0", 0)
        .addAddress(TUN_ADDRESS6, 126)
        .addRoute("::", 0)
        .addDnsServer(DNS_ADDRESS)
      applyAppRules(builder, request)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) builder.setMetered(false)
      val fd = builder.establish() ?: throw IllegalStateException("VPN permission was revoked")
      tun = fd
      if (old != null && old !== fd) closeQuietly(old)
      startCore(fd, request)
      attempts = 0
      publish(State.CONNECTED)
      showNotification()
      startProbe()
    } catch (e: Exception) {
      Log.e(TAG, "connect failed", e)
      coreFailed(e.message ?: e.toString())
    }
  }

  private fun startCore(fd: ParcelFileDescriptor, request: Request) {
    val json = JSONObject(request.config)
    val env = json.optJSONObject("env") ?: JSONObject()
    env.put("xray.tun.fd", fd.fd.toString())
    env.put("xray.location.asset", geoDir(this).absolutePath)
    json.put("env", env)
    XrayCore.run(json.toString())
    if (request.target.isNotEmpty()) XrayCore.setBalancerTarget(BALANCER, request.target)
  }

  /** With the kill switch the TUN stays up with nothing reading it, so every packet is dropped. */
  @Synchronized
  private fun coreFailed(message: String) {
    val hold = current?.killSwitch == true && tun != null
    when (KillSwitchPolicy.onCoreFailure(hold)) {
      KillSwitchPolicy.FailureAction.KEEP_TUN_AND_RETRY -> {
        stopCore()
        publish(State.BLOCKED, message)
        showNotification()
        val delay = KillSwitchPolicy.backoffSeconds(attempts++).toLong()
        retry = worker.schedule({ retryCore() }, delay, TimeUnit.SECONDS)
      }
      KillSwitchPolicy.FailureAction.STOP -> fail(message)
    }
  }

  @Synchronized
  private fun retryCore() {
    retry = null
    val request = current ?: return
    val fd = tun ?: return
    if (state != State.BLOCKED) return
    try {
      stopCore()
      startCore(fd, request)
      attempts = 0
      publish(State.CONNECTED)
      showNotification()
      startProbe()
    } catch (e: Exception) {
      Log.w(TAG, "core restart failed", e)
      coreFailed(e.message ?: e.toString())
    }
  }

  /** Watches the tunnel only while the kill switch is on; three failures in a row block. */
  private fun startProbe() {
    if (current?.killSwitch != true || probe != null) return
    val check = KillSwitchPolicy.Probe()
    probe = worker.scheduleWithFixedDelay({
      // The request itself stays outside the lock: Disconnect on the main thread must not wait for it.
      val ok = try {
        XrayCore.delay(PING_URL, XrayCore.balancerTarget(BALANCER), 5000) >= 0
      } catch (_: Exception) {
        false
      }
      applyProbe(check, ok)
    }, PROBE_SECONDS, PROBE_SECONDS, TimeUnit.SECONDS)
  }

  /** A check that finishes after Disconnect or a restart must not bring "blocked" back. */
  @Synchronized
  private fun applyProbe(check: KillSwitchPolicy.Probe, ok: Boolean) {
    if (probe == null) return
    when (check.record(ok)) {
      KillSwitchPolicy.ProbeState.BLOCKED -> if (state == State.CONNECTED) {
        publish(State.BLOCKED, "server unreachable")
        showNotification()
      }
      KillSwitchPolicy.ProbeState.CONNECTED -> if (state == State.BLOCKED && retry == null) {
        publish(State.CONNECTED)
        showNotification()
      }
      null -> Unit
    }
  }

  private fun stopProbe() {
    probe?.cancel(false)
    probe = null
  }

  private fun cancelRetry() {
    retry?.cancel(false)
    retry = null
  }

  @Synchronized
  private fun applyKillSwitch(on: Boolean) {
    val request = current ?: return
    current = request.withKillSwitch(on)
    if (on) {
      startProbe()
      return
    }
    stopProbe()
    if (state == State.BLOCKED) fail(lastError ?: "server unreachable")
  }

  // Xray's own sockets must bypass the tunnel so its traffic to the server never
  // loops: the app is left out in every mode.
  private fun applyAppRules(builder: Builder, request: Request) {
    val apps = request.apps.filter { it != packageName }
    when (request.appMode) {
      "include" -> {
        var added = 0
        apps.forEach {
          try {
            builder.addAllowedApplication(it)
            added++
          } catch (_: Exception) {
            // Uninstalled since it was chosen.
          }
        }
        if (added == 0) builder.addDisallowedApplication(packageName)
      }
      "exclude" -> {
        builder.addDisallowedApplication(packageName)
        apps.forEach {
          try {
            builder.addDisallowedApplication(it)
          } catch (_: Exception) {
          }
        }
      }
      else -> builder.addDisallowedApplication(packageName)
    }
  }

  private fun fail(message: String) {
    cancelRetry()
    stopProbe()
    stopCore()
    closeTun()
    publish(State.ERROR, message)
    stopForegroundCompat()
    stopSelf()
  }

  @Synchronized
  private fun shutdown() {
    cancelRetry()
    stopProbe()
    stopCore()
    closeTun()
    publish(State.DISCONNECTED)
    stopForegroundCompat()
    stopSelf()
  }

  private fun stopCore() {
    try {
      XrayCore.stop()
    } catch (e: Exception) {
      Log.w(TAG, "stop failed", e)
    }
  }

  private fun closeTun() {
    tun?.let { closeQuietly(it) }
    tun = null
  }

  private fun closeQuietly(fd: ParcelFileDescriptor) {
    try {
      fd.close()
    } catch (_: Exception) {
    }
  }

  override fun onRevoke() {
    // Another VPN app took over, or the user turned us off in system settings.
    shutdown()
  }

  override fun onDestroy() {
    if (state == State.CONNECTED || state == State.CONNECTING || state == State.BLOCKED) shutdown()
    worker.shutdownNow()
    if (running === this) running = null
    super.onDestroy()
  }

  private fun showNotification() {
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      manager.createNotificationChannel(
        NotificationChannel(CHANNEL_ID, "VPN", NotificationManager.IMPORTANCE_LOW),
      )
    }
    val launch = packageManager.getLaunchIntentForPackage(packageName)
    val open = PendingIntent.getActivity(this, 0, launch, PendingIntent.FLAG_IMMUTABLE)
    val stop = PendingIntent.getService(
      this,
      1,
      Intent(this, XrayVpnService::class.java).setAction(ACTION_STOP),
      PendingIntent.FLAG_IMMUTABLE,
    )
    val ru = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LANGUAGE, "ru") != "en"
    val text = when {
      state == State.CONNECTED -> if (ru) "Подключено" else "Connected"
      state == State.BLOCKED ->
        if (ru) "Нет связи с сервером — интернет заблокирован" else "No connection to the server — internet blocked"
      else -> if (ru) "Подключение…" else "Connecting…"
    }
    val notification: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
      .setSmallIcon(R.drawable.ic_stat_we1ss)
      .setContentTitle(title ?: "We1ssConnect")
      .setContentText(text)
      .setContentIntent(open)
      .setOngoing(true)
      .addAction(0, if (ru) "Отключить" else "Disconnect", stop)
      .build()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
    } else {
      startForeground(NOTIFICATION_ID, notification)
    }
  }

  private fun stopForegroundCompat() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) stopForeground(Service.STOP_FOREGROUND_REMOVE)
    else @Suppress("DEPRECATION") stopForeground(true)
  }
}
