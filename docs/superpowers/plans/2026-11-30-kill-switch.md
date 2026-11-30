# Kill switch and desktop VPN mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A kill switch on Android and the desktop that keeps traffic from going direct when the VPN server is lost, plus an optional desktop VPN (TUN) mode it relies on, and a Help screen.

**Architecture:** Shared settings gain `killSwitch` and `desktopMode`; the native layers own the
behaviour. Android keeps its TUN on failure and swaps TUNs without a gap. The desktop keeps the
in-process proxy for proxy mode and, in VPN mode, runs Xray with a `tun` inbound inside an
elevated helper (same executable, `--tun-helper`) controlled over a token-guarded localhost HTTP
API. Both natives probe the tunnel and publish a new `blocked` state.

**Tech Stack:** Expo / React Native (TypeScript, Jest), Kotlin VpnService, Go (Wails v2, Xray-core
`tun` inbound, libXray), GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-30-kill-switch-design.md`

## Global Constraints

- OpenWrt is untouched.
- Defaults: `killSwitch: false`, `desktopMode: 'proxy'`; stored settings without the keys read as defaults. Users who change nothing see no change, no admin prompt.
- Desktop kill switch only in VPN mode; in proxy mode the toggle is disabled with "Available in VPN mode" / «Доступно в режиме VPN».
- Blocked status text: "No connection to the server — internet blocked" / «Нет связи с сервером — интернет заблокирован», with Disconnect and Reconnect.
- Probe: every 5 s through the tunnel to `https://www.gstatic.com/generate_204` via the current balancer target, 3 failures in a row → `blocked` (kill switch on) or `error` (off); first success → `connected`.
- Android core-restart backoff with the kill switch on: 2, 5, 10, 30 s, then every 30 s.
- Turning the kill switch off while `blocked` = tunnel down, state `error`.
- Desktop VPN mode: Windows UAC once per connect (`runas`), Linux `pkexec`; no `pkexec` → VPN mode disabled with an explanation. Windows ships `wintun.dll` (amd64) next to the exe.
- Normal Disconnect / quit leaves no routes, DNS changes or WFP filters behind.
- Every new string in both `en` and `ru` of `src/lib/i18n.ts` (`ru: Dict` makes a missing key a type error); Russian copy first.
- Comments: at most 2 lines per block, explain why. No co-author trailers in commits.
- Release later for all platforms at once (not part of this plan).

## Review Focus

- Server switch while connected with the kill switch on must never pass a packet direct (Android: new TUN before old closes; desktop: balancer target change, not TUN restart). Test in Task 3 / Task 6.
- Pressing Disconnect while `blocked` must restore normal internet at once on both platforms (no leftover TUN, routes, WFP). Test in Task 3 / Task 6.
- Old stored settings (no `killSwitch`, no `desktopMode`) must load as off/proxy. Test in Task 1.
- Declined UAC / polkit prompt must end in `disconnected` with a message, never in a half-started helper or a set system proxy. Test in Task 5.
- A forged request to the helper's localhost port without the token must be refused (another local program could otherwise steer the VPN). Test in Task 5.

---

### Task 1: Shared settings, `blocked` state, start arguments

**Files:**
- Modify: `src/lib/types.ts` (Settings, DEFAULT_SETTINGS), `modules/xray-vpn/index.ts`, `modules/xray-vpn/index.web.ts`, `src/lib/vpn.ts`, `src/lib/i18n.ts`
- Test: `src/lib/store.test.ts` (create), `src/lib/vpn.test.ts` (create)

**Interfaces:**
- Produces: `Settings.killSwitch: boolean`, `Settings.desktopMode: 'proxy' | 'vpn'`; `VpnState = 'disconnected' | 'connecting' | 'connected' | 'blocked' | 'error'`; native `start(config, title, target, appMode, apps, killSwitch: boolean)`; desktop bridge `Start(config, title, target, mode: string, killSwitch: boolean)` and `KillSwitch(on: boolean)`; native `setKillSwitch(on: boolean): void`; `isActive()` true for `blocked` too; `connect()` passes `settings.killSwitch` and, on desktop, `settings.desktopMode`.

- [ ] **Step 1: Write failing tests.** `store.test.ts`: `loads old settings without killSwitch as off` — a saved state JSON lacking both keys → `settings.killSwitch === false`, `settings.desktopMode === 'proxy'`. `vpn.test.ts` (mock `xray-vpn`): `connect passes the kill switch` → `start` called with last arg `true` when `killSwitch` is on; `isActive is true while blocked` after an `onStatus` event `{state:'blocked'}`.
- [ ] **Step 2: Run `npx jest src/lib/store.test.ts src/lib/vpn.test.ts` — FAIL** (property missing / wrong arity).
- [ ] **Step 3: Implement** the interfaces above; `setKillSwitch` is called from the settings toggle later (Task 7). Add i18n keys used by later tasks now so later tasks only reference them: `killSwitch`, `killSwitchHint`, `killSwitchVpnOnly`, `blocked`, `blockedHint`, `reconnect`, `desktopMode`, `desktopModeProxy`, `desktopModeVpn`, `desktopModeHint`, `vpnModeNeedsAdmin`, `vpnModeNoPkexec`, `vpnModeDeclined`, `dnsMayLeak`, `systemLockdown`, `systemLockdownHint`, `help`, plus Help article keys (Task 7).
- [ ] **Step 4: Run `npx jest && npx tsc --noEmit && npx expo lint` — PASS.**
- [ ] **Step 5: Commit** `feat(apps): kill switch and desktop mode settings, blocked state`.

### Task 2: Android probe and kill switch policy (pure Kotlin, unit-tested)

**Files:**
- Create: `modules/xray-vpn/android/src/main/java/com/we1bschatten/xrayvpn/KillSwitchPolicy.kt`
- Modify: `modules/xray-vpn/android/build.gradle` (add `testImplementation "junit:junit:4.13.2"`)
- Test: `modules/xray-vpn/android/src/test/java/com/we1bschatten/xrayvpn/KillSwitchPolicyTest.kt`
- Modify: `.github/workflows/android.yml` (after prebuild: `./gradlew :xray-vpn:testReleaseUnitTest --no-daemon` in `android/`)

**Interfaces:**
- Produces: `object KillSwitchPolicy { fun backoffSeconds(attempt: Int): Int; fun onCoreFailure(killSwitch: Boolean): FailureAction /* KEEP_TUN_AND_RETRY | STOP */; class Probe(threshold: Int = 3) { fun record(ok: Boolean, killSwitch: Boolean): State? } }` where `record` returns the new state only on a change (`BLOCKED`, `ERROR`, `CONNECTED`).

- [ ] **Step 1: Tests:** `backoff is 2 5 10 30 then 30` (attempts 0..5 → 2,5,10,30,30,30); `failure keeps the tun with the kill switch` / `stops without it`; `three failures block`, `two failures do nothing`, `first success after blocked reconnects`, `three failures without kill switch is error`.
- [ ] **Step 2: Run `./gradlew :xray-vpn:testReleaseUnitTest` in a prebuilt `android/` (CI) — FAIL** (class missing). Locally there is no Android SDK: push the branch and read the CI result.
- [ ] **Step 3: Implement `KillSwitchPolicy`.**
- [ ] **Step 4: CI green.**
- [ ] **Step 5: Commit** `test(android): kill switch policy` + `feat(android): ...` as one or two commits.

### Task 3: Android service: gapless switch, keep TUN, probe, blocked

**Files:**
- Modify: `XrayVpnService.kt`, `XrayVpnModule.kt` (start gets `killSwitch`, new `Function("setKillSwitch")`, `"blocked"` in status mapping), notification text, `VpnTileService.kt` (blocked counts as on)

**Interfaces:**
- Consumes: `KillSwitchPolicy` (Task 2); `Request.killSwitch: Boolean` (persisted in `toJson`/`fromJson`, default false).
- Produces: `State.BLOCKED`; status string `"blocked"`.

- [ ] **Step 1:** `connect()`: build and `establish()` the new TUN first, start the core on the new fd, then close the old fd (no `closeTun()` before `establish()`).
- [ ] **Step 2:** On core failure call `KillSwitchPolicy.onCoreFailure`; KEEP → keep `tun`, stay foreground, publish BLOCKED, schedule core restart with `backoffSeconds`; STOP → today's `fail()`.
- [ ] **Step 3:** Probe thread while CONNECTED/BLOCKED: every 5 s `XrayCore.delay(PING_URL, XrayCore.balancerTarget(BALANCER), 5000)`; feed `Probe.record`; ERROR from the probe (kill switch off) calls `fail()`. Thread ends in `shutdown()`/`fail()`.
- [ ] **Step 4:** `setKillSwitch(false)` while BLOCKED → `fail(lastError)`; true → just stored for the running request.
- [ ] **Step 5: Manual phone check (CI cannot reach a dead server reliably):** kill switch on, connect to a server, block the server (turn it off in the panel) → within ~15 s "blocked", browser fails, IP-check site does not show the real IP; switch servers 10 times while loading a page — never the real IP; Disconnect → internet back. Record the result in the PR. CI: `smoke` stays green.
- [ ] **Step 6: Commit** `feat(android): kill switch keeps the tunnel, servers switch without a gap`.

### Task 4: Desktop config for VPN mode

**Files:**
- Modify: `desktop/config.go` → `func desktopConfig(phoneJSON, geoDir string, opt configOptions) (string, error)` with `type configOptions struct { Mode string /* "proxy"|"vpn" */; GOOS string; IPv6 bool; ResolvedDNS bool }`
- Create: `desktop/config_test.go`
- Modify: `.github/workflows/android.yml` desktop job: `go vet ./... && go test ./...` in `desktop/` after "Export the screens" (embed needs `frontend/dist`).

**Interfaces:**
- Produces: `desktopConfig` as above; `blackholeConfig(tunConfig string) (string, error)` — same inbound, every rule and outbound replaced by one `blackhole` outbound (used by Task 6).

- [ ] **Step 1: Tests** (exact values): `proxy mode keeps socks 10808 and http 10809`; `vpn mode has one tun inbound tagged tun-in` with `gateway: ["172.19.0.1/30"]` (+ `"fdfe:dcba:9876::1/126"` when IPv6), `dns: ["172.19.0.2"]`, `autoSystemRoutingTable: ["0.0.0.0/0"]` (+ `"::/0"` with IPv6); `windows vpn mode blocks dns leaks` → `autoSystemWfpBlockLeak == ["dns","misconfigtun"]` when IPv6 off, `["dns"]` when on; `linux vpn mode takes over dns only with resolved` → `autoSystemDnsToGateway` true iff `ResolvedDNS`; `blackhole config keeps the tun and drops everything`.
- [ ] **Step 2: `go test ./...` in `desktop/` — FAIL.**
- [ ] **Step 3: Implement.** The DNS address is gateway+1 as the Xray README requires; the shared rule `tun-in, port 53 -> dns-out` stays.
- [ ] **Step 4: PASS** (locally: `npm run desktop:web` first, then `go test ./...` in `desktop/`).
- [ ] **Step 5: Commit** `feat(desktop): Xray config for a VPN mode with a TUN`.

### Task 5: Elevated helper and its client

**Files:**
- Create: `desktop/helper.go` (server side, `--tun-helper` entry), `desktop/helper_client.go`, `desktop/elevate_windows.go`, `desktop/elevate_linux.go`, `desktop/helper_test.go`
- Modify: `desktop/main.go` (dispatch `--tun-helper <port> <tokenFile>` before Wails starts)

**Interfaces:**
- Produces: `type engine interface { Start(config, target string) error; Stop() error; SetTarget(target string) error; Traffic() (string, error); Observation() (string, error); BalancerTarget() (string, error); Delay(url, outboundTag string, timeoutMs int) (int64, error); Running() bool }`; `localEngine` (wraps `xraybridge`), `helperEngine` (HTTP client); `func launchHelper() (*helperEngine, error)` — picks a free 127.0.0.1 port, writes a 32-byte random token to a 0600 file in the app dir, elevates, waits up to 30 s for `/health`; returns `errDeclined` when the user cancels (Windows `ERROR_CANCELLED` 1223, pkexec exit 126) and `errNoPkexec` when `pkexec` is not on PATH.
- Helper HTTP: `POST /start {config,target,killSwitch}`, `POST /stop`, `POST /target {target}`, `POST /killswitch {on}`, `GET /traffic`, `GET /observation`, `GET /balancer`, `GET /delay?url=&tag=&ms=`, `GET /health`; header `Authorization: Bearer <token>`, anything else → 401; listens on 127.0.0.1 only; exits when `/stop` is followed by no request for 10 s or its parent PID disappears.

- [ ] **Step 1: Tests** with `httptest` and a fake engine: `helper refuses a request without the token` (401, engine untouched), `helper refuses a wrong token`, `client start reaches the engine` (config and target passed through exactly), `helper only listens on loopback` (listener address is 127.0.0.1), `declined elevation maps to errDeclined` (table of exit codes).
- [ ] **Step 2: FAIL.**
- [ ] **Step 3: Implement.** Windows elevation: `ShellExecuteExW` with verb `runas`, `SEE_MASK_NOCLOSEPROCESS`, hidden window; Linux: `exec.Command("pkexec", exe, "--tun-helper", ...)`.
- [ ] **Step 4: PASS.**
- [ ] **Step 5: Commit** `feat(desktop): elevated helper that runs the TUN`.

### Task 6: Desktop app wiring: mode, kill switch, probe, cleanup

**Files:**
- Modify: `desktop/app.go`, `desktop/tray.go`, `desktop/store.go` (flag `helperFlagKey`), `modules/xray-vpn/index.web.ts`
- Create: `desktop/probe.go`, `desktop/probe_test.go`

**Interfaces:**
- Consumes: `engine`, `launchHelper`, `desktopConfig`, `blackholeConfig`.
- Produces: `App.Start(config, title, target, mode string, killSwitch bool)`, `App.KillSwitch(on bool)`, `App.VPNModeAvailable() (bool, string)` (false + `"noPkexec"` on Linux without pkexec); `type probe struct{...}; func (p *probe) record(ok, killSwitch bool) (state string, changed bool)` — same rules as the Android policy.

- [ ] **Step 1: Tests:** probe table (same cases as Task 2); `vpn start failure with kill switch loads the blackhole config` (fake engine sees `blackholeConfig`); `disconnect while blocked stops the helper` (fake helper `Stop` called, state `disconnected`); `server switch in vpn mode only sets the target` (no `Stop`/`Start` on the engine).
- [ ] **Step 2: FAIL.**
- [ ] **Step 3: Implement.** Proxy mode: today's path with `localEngine`. VPN mode: `launchHelper()` then `Start`; errors `errDeclined` / `errNoPkexec` → `disconnected` with `vpnModeDeclined` / `vpnModeNoPkexec` (system proxy never touched in VPN mode). Probe goroutine every 5 s while connected/blocked. Linux: `resolvedManagesDNS() bool` (`resolvectl status` succeeds and `systemctl is-active systemd-resolved` is `active`) feeds `configOptions.ResolvedDNS`; when false the app emits a `warning` event shown once with `dnsMayLeak`. `startup()`: if `helperFlagKey` is set, the previous run did not exit cleanly → status error with the cleanup hint (Linux `resolvectl revert`), then clear it.
- [ ] **Step 4: PASS.**
- [ ] **Step 5: Real check on Windows** (build with `wails build`, scratch APPDATA as in earlier releases): VPN mode connect → UAC → adapter + routes; a non-browser program (e.g. `curl` without proxy) shows the server IP; block the server → blocked within ~15 s, `curl` fails; Disconnect → `route print` has no TUN routes, internet back; decline UAC → disconnected with the message. Linux check on a systemd-resolved desktop or VM if available, otherwise say so in the PR.
- [ ] **Step 6: Ship `wintun.dll`:** download the pinned Wintun release in the desktop CI job (SHA-256 checked) into `desktop/build/windows/` and add it to the NSIS install list next to the exe.
- [ ] **Step 7: Commit** `feat(desktop): VPN mode with a kill switch`.

### Task 7: Settings, home screen and Help

**Files:**
- Modify: `src/app/(tabs)/settings.tsx`, `src/app/(tabs)/index.tsx`, `src/components/ConnectOrb.tsx` (blocked look), `src/lib/i18n.ts`
- Create: `src/app/help.tsx`, `src/lib/help.ts` (articles as data: `{ id, titleKey, bodyKeys, platforms: ('android'|'desktop')[] }[]`), `src/lib/help.test.ts`

**Interfaces:**
- Consumes: Task 1 settings and keys; `XrayVpn.setKillSwitch`; desktop `VPNModeAvailable()` via `index.web.ts` as `vpnModeAvailable?(): Promise<{ ok: boolean; reason: string }>`.
- Produces: route `/help`.

- [ ] **Step 1: Test** `help.test.ts`: `android shows the system lockdown article and not the modes article`, `desktop shows modes and kill switch, not system lockdown` (filter function `helpArticles(platform)`).
- [ ] **Step 2: FAIL. Step 3: Implement.** Settings: section «Защита»: kill switch row (switch; on desktop disabled in proxy mode with `killSwitchVpnOnly`); desktop: segmented «Режим: Прокси / VPN» with `desktopModeHint`, change while connected → `reconnectIfActive()`; Android: row `systemLockdown` opening `Settings.ACTION_VPN_SETTINGS` (new module function `openVpnSettings()`); «Справка» row → `/help`. Home: `blocked` shows `blocked` + `blockedHint`, warning colour, buttons Disconnect and Reconnect (`connect()`).
- [ ] **Step 4: `npx jest && npx tsc --noEmit && npx expo lint` — PASS.** Screenshots of Settings, Help and the blocked home screen on the desktop build attached to the PR.
- [ ] **Step 5: Commit** `feat(apps): kill switch settings, blocked status and a Help screen`.

### Task 8: Docs site and PR

**Files:**
- Create/Modify: `docs/content/docs/ru/features/kill-switch.mdx`, `docs/content/docs/en/features/kill-switch.mdx`, `docs/content/docs/{ru,en}/desktop.mdx` (modes, admin rights, wintun), the features `meta.json`.

- [ ] **Step 1:** Pages with the same content as Help, including Limitations from the spec.
- [ ] **Step 2:** Docs build in CI green.
- [ ] **Step 3:** Open the PR (body in Russian, no co-author trailer, Claude Code line at the end), list the manual checks done and not done. Ask the owner before merging.
