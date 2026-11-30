package com.we1bschatten.xrayvpn

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KillSwitchPolicyTest {
  @Test
  fun backoffIs2_5_10_30ThenStays30() {
    assertEquals(listOf(2, 5, 10, 30, 30, 30), (0..5).map { KillSwitchPolicy.backoffSeconds(it) })
  }

  @Test
  fun failureKeepsTheTunWithTheKillSwitch() {
    assertEquals(KillSwitchPolicy.FailureAction.KEEP_TUN_AND_RETRY, KillSwitchPolicy.onCoreFailure(true))
  }

  @Test
  fun failureStopsWithoutTheKillSwitch() {
    assertEquals(KillSwitchPolicy.FailureAction.STOP, KillSwitchPolicy.onCoreFailure(false))
  }

  @Test
  fun threeFailuresBlock() {
    val p = KillSwitchPolicy.Probe()
    assertNull(p.record(false, killSwitch = true))
    assertNull(p.record(false, killSwitch = true))
    assertEquals(KillSwitchPolicy.ProbeState.BLOCKED, p.record(false, killSwitch = true))
  }

  @Test
  fun twoFailuresThenSuccessChangeNothing() {
    val p = KillSwitchPolicy.Probe()
    p.record(false, killSwitch = true)
    p.record(false, killSwitch = true)
    assertNull(p.record(true, killSwitch = true))
    assertNull(p.record(false, killSwitch = true))
  }

  @Test
  fun firstSuccessAfterBlockedReconnects() {
    val p = KillSwitchPolicy.Probe()
    repeat(3) { p.record(false, killSwitch = true) }
    assertNull(p.record(false, killSwitch = true))
    assertEquals(KillSwitchPolicy.ProbeState.CONNECTED, p.record(true, killSwitch = true))
  }

  @Test
  fun threeFailuresWithoutKillSwitchIsError() {
    val p = KillSwitchPolicy.Probe()
    repeat(2) { p.record(false, killSwitch = false) }
    assertEquals(KillSwitchPolicy.ProbeState.ERROR, p.record(false, killSwitch = false))
  }
}
