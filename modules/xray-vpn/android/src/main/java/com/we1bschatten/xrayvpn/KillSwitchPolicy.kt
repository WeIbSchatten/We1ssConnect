package com.we1bschatten.xrayvpn

/** Decisions of the kill switch, kept apart from the service so they run as plain JVM tests. */
object KillSwitchPolicy {
  enum class FailureAction { KEEP_TUN_AND_RETRY, STOP }

  enum class ProbeState { CONNECTED, BLOCKED }

  private val BACKOFF = intArrayOf(2, 5, 10, 30)

  /** Seconds before the core is started again after failure number [attempt] (from 0). */
  fun backoffSeconds(attempt: Int): Int = BACKOFF[attempt.coerceIn(0, BACKOFF.size - 1)]

  fun onCoreFailure(killSwitch: Boolean): FailureAction =
    if (killSwitch) FailureAction.KEEP_TUN_AND_RETRY else FailureAction.STOP

  /** Three failed checks in a row mean the server is lost; the first success brings it back. */
  class Probe(private val threshold: Int = 3) {
    private var fails = 0
    private var blocked = false

    fun record(ok: Boolean): ProbeState? {
      if (ok) {
        fails = 0
        if (!blocked) return null
        blocked = false
        return ProbeState.CONNECTED
      }
      fails++
      if (blocked || fails < threshold) return null
      blocked = true
      return ProbeState.BLOCKED
    }
  }
}
