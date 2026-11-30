# Kill switch and a VPN mode on the desktop

Date: 2026-11-30. Clients: Android, Windows, Linux. OpenWrt is out of scope.

## Intent

Users asked for a kill switch: once they press Connect, losing the connection to the VPN
server must not send their traffic out directly. Connections simply fail until the VPN is
back or the user presses Disconnect themselves.

On Android the tunnel already carries all traffic, so the gap is only the moments the app
tears the tunnel down itself. On the desktop the app is a system proxy today: browsers go
through it, most other programs and all UDP never do, even while connected. A kill switch
that "blocks in principle" therefore needs a real VPN mode on the desktop first.

## Decided by the owner

- A kill switch toggle in Settings on Android and on the desktop.
- The desktop keeps the system proxy and gains a VPN mode (TUN, all programs). The mode is a
  switch in Settings. **The default stays the system proxy**; VPN mode is an option the user
  turns on. Updated installs keep working exactly as before.
- A "Help" (Справка) section in Settings explains the modes and the kill switch.

## Proposed by the builder, accepted with the design

- The kill switch is **off by default** (it can leave someone offline until they press
  Disconnect, which is a surprise for people who did not ask for it).
- On the desktop the kill switch works only in VPN mode. In proxy mode the toggle is disabled
  with the note "Available in VPN mode".
- While blocked the app shows "No connection to the server — internet blocked" with
  Disconnect and Reconnect.
- Android Settings link to the system option "Block connections without VPN", which also
  covers the moment the system kills the app.
- The help texts also go to the docs site (ru, en).

## Goals

- Kill switch on: from Connect until Disconnect, no traffic of the protected apps or programs
  leaves outside the tunnel: not on a server outage, not on a core error, not while switching
  servers.
- Desktop VPN mode: every program on the computer goes through Xray, with the same routing
  rules as on the phone (RU direct, LAN bypass, ad blocking, custom rules).
- The user always sees whether they are protected, blocked, or disconnected.

## Non-goals

- OpenWrt (it has its own service model).
- Per-app selection on the desktop (Android keeps its include/exclude list).
- Surviving a crash of the desktop app or its helper (see Limitations).
- macOS.

## Anti-goals (failure even if it works)

- Any change for users who touch nothing: same proxy mode, no admin prompt, no blocking.
- A kill switch that silently stops blocking (for example after a server switch or a core
  restart) while the UI still says "protected".
- Leaving the computer or phone without internet after the user pressed Disconnect, or after
  turning the kill switch off.
- Leaving system routes, DNS settings or firewall filters behind after a normal Disconnect or
  app exit.

## Today

- Android (`modules/xray-vpn/.../XrayVpnService.kt`): `connect()` closes the TUN before it
  builds a new one (gap on server switch); `fail()` closes the TUN on any error, so traffic
  goes direct; `onRevoke()` shuts down. Nothing watches whether the server is reachable: while
  Xray runs and the server is down, traffic already fails rather than leaks.
- Desktop (`desktop/app.go`, `config.go`, `proxy_*.go`): Xray runs in-process with SOCKS
  10808 and HTTP 10809; `setSystemProxy(true)` points WinINet (Windows) or the desktop
  environment (Linux) at it. On any error `disconnectCore()` turns the proxy off. The shared
  config already carries a TUN inbound tagged `tun-in` and the rule
  `tun-in, port 53 -> dns-out`; `desktopConfig()` swaps the inbound for SOCKS/HTTP.
- The pinned Xray (`core/go.mod`) has the `tun` inbound for Windows (Wintun) and Linux with
  `autoSystemRoutingTable`, `autoOutboundsInterface`, Windows `autoSystemWfpBlockLeak` and
  Linux `autoSystemDnsToGateway` (systemd-resolved only). Routes and WFP filters exist while
  Xray runs and are removed when it exits.

## Approaches considered (desktop)

1. **VPN mode with a TUN (chosen).** All programs go through the tunnel; the kill switch
   keeps the TUN and its routes up until Disconnect. Needs admin rights (UAC on Windows,
   polkit on Linux) and shipping `wintun.dll`.
2. **Firewall on top of the proxy.** Block everything but the Xray process while the kill
   switch is on. Programs that cannot use a proxy lose the internet even while the VPN works.
   Rejected: unusable.
3. **Proxy only, keep the proxy on failure.** Protects only proxy-aware programs. Rejected:
   does not "block in principle".

## Design

### Settings and state (shared code)

- `Settings` gains `killSwitch: boolean` (default `false`) and `desktopMode: 'proxy' | 'vpn'`
  (default `'proxy'`, ignored on Android). Existing stored settings without these keys read as
  the defaults.
- Connection states gain `blocked`: the user asked to be connected, the kill switch is on, and
  the tunnel is up but no traffic gets through. Shown on the home screen, the Android
  notification and tile, and the desktop tray.
- Reachability: while connected, the app probes through the tunnel (the existing ping
  machinery or a small HTTP 204 check) every few seconds; after several failures in a row the
  state is `blocked` (kill switch on) or `error` as today (off). It returns to `connected` on
  the first success. The builder picks interval and threshold; target: blocked shown within
  about 15 s of the outage.
- Turning the kill switch off while `blocked` behaves as if it had been off: the tunnel goes
  down and the state is `error` with the last message. Changing the desktop mode while
  connected needs a reconnect, like other config settings today (`reconnectIfActive`).
- Reconnect button: restarts the core with the same config. With auto server selection the
  balancer already moves to a working server; no extra failover logic.

### Android

Changes in `XrayVpnService`:

- **Server switch without a gap (always, not only with the kill switch).** Build the new TUN
  with `establish()` while the old one is still open, start the core on the new fd, then
  close the old fd. A second `establish()` from the same app makes the system route through
  the new interface right away (the ToyVpn sample does this), so there is no moment without a
  tunnel.
- **Kill switch on, core fails** (start error, crash): keep the TUN open, do not call
  `stopSelf()`, publish `blocked`, retry starting the core with backoff (for example 2, 5,
  10, 30 s, then every 30 s). Packets sent into a TUN nobody reads are dropped, so nothing
  leaks. Kill switch off: today's `fail()`.
- **Revoke** (another VPN app, or the user switched the VPN off in system settings): shut down
  as today; Android does not let the app keep the tunnel.
- **System lockdown link.** Settings show "Block connections without VPN (system)" opening
  `Settings.ACTION_VPN_SETTINGS`, with a help line on what it adds (protection while the app
  is not running).
- Stop from the notification, tile or app remains the only way out of `blocked`.

### Desktop VPN mode

- **Config.** `desktopConfig()` gets the mode. For `vpn` it keeps one inbound, protocol `tun`,
  tag `tun-in` (the shared rules refer to it), with `gateway` addresses, `autoSystemRoutingTable`
  for 0.0.0.0/0 and ::/0 (IPv6 only when the IPv6 setting is on), `dns` pointing at the
  gateway, and the default `autoOutboundsInterface`. Windows adds
  `autoSystemWfpBlockLeak: ["dns"]`, plus `"misconfigtun"` when IPv6 is off so IPv6 cannot go
  around the TUN. Linux sets `autoSystemDnsToGateway: true` when systemd-resolved manages DNS;
  otherwise it starts without it and the UI warns that DNS may go outside the VPN.
  Proxy mode is unchanged.
- **Privileges.** TUN needs admin. The app itself stays unelevated. In VPN mode Connect starts
  an elevated helper: the same executable with a helper flag, launched through `runas`
  (Windows, one UAC prompt per connect) or `pkexec` (Linux, one polkit prompt). The helper
  runs Xray with the TUN config and exposes control to the app on 127.0.0.1 only, guarded by a
  random token passed at launch. The app talks to it for start, stop, set balancer target,
  traffic, observation and server switch. Declining the prompt returns to `disconnected` with
  a clear message. The builder may choose the IPC (Xray's own API inbound for stats and
  balancer plus a tiny control endpoint, or one small HTTP endpoint).
- **Kill switch in VPN mode.** On a core error the helper keeps the TUN up with the routes
  (Xray running with every outbound failing, or a blackhole config) and the app shows
  `blocked`; Reconnect re-sends the config. Kill switch off: the helper stops and the routes go
  away (today's semantics for errors).
- **Server switch** in VPN mode goes through the helper and must not drop the routes in between
  (reload outbounds or set the balancer target rather than restarting the TUN where possible).
- **Shipping.** Windows installer adds `wintun.dll` (amd64) next to the exe. Linux needs
  `pkexec`; without it VPN mode is disabled with an explanation.
- **Exit.** Disconnect, quitting from the tray, and closing the app stop the helper, which
  removes routes, DNS changes and WFP filters. On next start, if the helper flag file says a
  helper was running, the app checks for a stale adapter/routes and tells the user how to
  clear them (Linux `resolvectl revert`), the same way it already restores a stale system proxy.

### Help (Справка)

A "Help" entry in Settings opens a screen with short articles: VPN and proxy modes (what each
covers, why VPN mode asks for admin rights), the kill switch (what "blocked" means, how to get
out), and on Android the system "Block connections without VPN" option. Same texts on the docs
site under `docs/content/docs/{ru,en}/` (a new page per topic or a section in existing pages),
plus the history entry at release time.

### Release

All platforms at once (owner's rule): version files, CHANGELOG, docs history, release notes.

## Limitations (stated in Help)

- Desktop: if the app or its helper crashes, Xray exits and its routes and filters go with it,
  so traffic is no longer blocked. Android covers this with the system lockdown option; the
  desktop has no equivalent in this version.
- Desktop proxy mode has no kill switch.
- Linux without systemd-resolved: DNS can leave outside the VPN in VPN mode.

## Testing

- Go: `desktopConfig` for both modes on both OSes (exact inbound, routing table, WFP and DNS
  fields), helper token check, IPC start/stop.
- TypeScript: settings defaults for old stored data, state machine connected → blocked →
  connected, Help screen strings in both languages.
- Android: the CI smoke run on the emulator connects, switches servers, stops; the kill switch
  path (core failure keeps the TUN) needs a manual check on a phone.
- Desktop: real check on Windows (UAC, adapter, routes, WFP, DNS, blocked on server outage,
  clean exit) and on a Linux desktop with systemd-resolved; CI builds both.

## Left to the builder

IPC shape between app and helper, probe interval and threshold, retry backoff numbers,
gateway addresses and MTU, exact Help wording (Russian first, English second), tray and
notification texts, how to simulate an outage in tests.
