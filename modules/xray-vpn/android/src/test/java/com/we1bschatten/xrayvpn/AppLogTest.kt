package com.we1bschatten.xrayvpn

import org.junit.Assert.assertEquals
import org.junit.Test

class AppLogTest {
  @Test
  fun secretsStayOutOfTheLog() {
    for ((text, shown) in listOf(
      "dial tcp vpn.example.com:443: refused" to "dial tcp …: refused",
      "dial tcp 203.0.113.7:8443 timeout" to "dial tcp … timeout",
      "dial [2001:db8::1]:443 failed" to "dial … failed",
      "bad link vless://id@host:1?a=b#Name here" to "bad link … here",
      "user ce8d33df-3a64-4f10-8f9b-91c3a8e0c005 unknown" to "user … unknown",
      "key xQ2f8Zr1kLm90TtYpOaBcDeFgH12 rejected" to "key … rejected",
      "dial [2a05::1]:443 failed" to "dial … failed",
      "dial router:8443 failed" to "dial … failed",
      "short id 6ba85179e30d4fc2 refused" to "short id … refused",
      "server unreachable" to "server unreachable",
      "VPN permission was revoked" to "VPN permission was revoked",
    )) {
      assertEquals(shown, AppLog.clean(text))
    }
  }
}
