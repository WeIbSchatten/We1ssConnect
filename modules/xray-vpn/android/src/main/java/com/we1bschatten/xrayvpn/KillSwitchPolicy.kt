package com.we1bschatten.xrayvpn

object KillSwitchPolicy {
  enum class FailureAction { KEEP_TUN_AND_RETRY, STOP }

  enum class ProbeState { CONNECTED, BLOCKED, ERROR }

  fun backoffSeconds(attempt: Int): Int = 0

  fun onCoreFailure(killSwitch: Boolean): FailureAction = FailureAction.STOP

  class Probe(private val threshold: Int = 3) {
    fun record(ok: Boolean, killSwitch: Boolean): ProbeState? = null
  }
}
