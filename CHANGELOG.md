# Changelog

The full history with details is in the documentation:
[русский](https://weibschatten.github.io/We1ssConnect/ru/docs/help/history/) ·
[English](https://weibschatten.github.io/We1ssConnect/docs/help/history/).

## 1.14.5

- **Windows:** updating from the app works. Up to 1.11.5 the app showed an error and asked to install by hand, and from 1.14.0 the installer started but its window stayed hidden. The fix is in the new installer, so the button works in the versions you already have too.
- Seven new colour themes, as in the We1ssBoard panel: Obsidian and the six editions of Energy, which are Classic, Sugarfree, Winter, Coconut, Tropical and Red. In Settings → Appearance every theme now has a sample.
- iPhone and iPad with iOS 26 and newer: cards and the tab bar are made of Liquid Glass. Settings → Appearance → Liquid Glass turns it off.

## 1.14.4

- Linux, VPN mode: DNS queries always go through the VPN. Before, when a DNS server was written into `/etc/resolv.conf` by hand, or something other than systemd-resolved managed DNS, the names of sites could be looked up past the VPN, also while the kill switch was blocking. The traffic itself did not go past it.

## 1.14.3

- iPhone and iPad: on the first start the app shows what data it uses.
- All devices: the settings have a [privacy policy](https://weibschatten.github.io/We1ssConnect/docs/help/privacy/).
- On the first start the app takes the language of the device: Russian, or English for every other language. An update does not change your language.

## 1.14.2

- **macOS:** the app is signed and checked by Apple, so a downloaded file opens without a visit to Privacy & Security.
- The connect button takes the colour of the chosen theme, on the phone and the computer: an outline while the VPN is off, filled when it is on. The colours are a little brighter.
- Computer: the tray icon (on a Mac, the one in the menu bar) shows whether the VPN is on, and its menu names the state and the server. You can connect, disconnect and pick another server there without opening the window.
- macOS: a click on the icon in the menu bar opens the menu, not the window.
- macOS 26 and newer: a Liquid Glass window and a new app icon. Settings → Appearance turns the transparency off.
- macOS: an arrow in the `.dmg` window shows where to drag the app.

## 1.14.1

- **macOS.** We1ssConnect for macOS 13 and newer, Intel and Apple processors: the same screens, Proxy and VPN modes, the kill switch, updates from the app. Installs with one command.
- iPhone and iPad: a first build for those who have a paid Apple developer account. The file in the release is not signed, you have to sign it yourself. We have not tested the VPN on a real iPhone.
- Linux: installs with one command on Ubuntu, Mint, Debian, Fedora, Arch, openSUSE and systems based on them; the same command updates and removes it.
- Linux: the program now runs on Ubuntu 22.04, Debian 12 and Mint 21; 1.14.0 asks for a newer system and does not start there.
- macOS and Linux, VPN mode: when a server's address is a name and not numbers, the connection can no longer end up without internet because that name was looked up through the tunnel itself.
- Linux, VPN mode: the kill switch blocks the internet also when the connection fails from the very start; before, it did not work in that case.
- Linux: when the system ends the app, your proxy settings come back; after an update the new version opens by itself.

## 1.14.0

- Computer: the app for Windows and Linux is rewritten in Rust. The screens are the same; servers, logins and settings are kept.
- Company profiles. When the We1ssBoard panel (1.13.0 or later) allows employees to connect only through We1ssConnect, the app shows no servers, addresses or links and picks the server itself.
- Android: the same logic as on the computer, rewritten in Rust; the screens are still native. Servers, logins and settings are kept. Settings have "Send the log" for when something does not work: there are no keys or addresses in it.
- Android: the server you switched to stays after a restart of the core and for the quick settings tile; before, both went back to the one you connected with.
- Two-factor login: if you turned the protection on in the client portal, the app asks for the code from your authenticator app or mail, or for a recovery code.
- Computer: disconnecting puts back the proxy settings you had; before, your own proxy was switched off.
- Computer: the kill switch now watches the server you picked; before, it watched the fastest one and could miss that yours was lost.
- Computer: a crash of the Xray core no longer closes the app; the delay of Hysteria2 servers is shown on a Russian Windows.
- The delay of servers with an IPv6 address is measured, on the phone too.

## 1.11.5

- Kill switch (Settings → Protection, off by default): when the server is lost, traffic does not go around the VPN; the internet is blocked and the app shows "No connection to the server — internet blocked" with Disconnect and Reconnect until the server answers again.
- Computer: a new VPN mode next to the system proxy (still the default). Every program goes through the server, not only browsers; it needs administrator rights on connect (UAC on Windows, pkexec on Linux). The kill switch works in this mode.
- Android: switching servers no longer drops the tunnel for a moment; Settings link to the system option "Block connections without VPN".
- A Help screen in Settings explains the modes and the kill switch.

## 1.11.4

- OpenWrt: the service is controlled like in podkop. Start, Stop and Restart run or stop the tunnel now; autostart at boot is a separate switch on Diagnostics, with a large Start button on the overview and the service state on every page. A stopped tunnel stays stopped when settings change or lists refresh. New commands: `we1ssconnect start|stop|restart|enable|disable`.
- OpenWrt: a package upgrade keeps the service and autostart as they were (Connect from 1.11.3 carries over) and no longer deletes the downloaded Xray; a fresh install starts stopped with autostart off.
- The phone and computer apps are unchanged.

## 1.11.3

- Phone and computer: with "Russian sites directly" or "Block ads" on, the VPN connects at once instead of waiting for ~100 MB of rule files from GitHub; the presets now need a 9 MB cut-down copy, refreshed in the background, so ad blocking and Russian sites work again on slow or blocked links.
- Android: the notification and the quick-settings tile show the We1ss mark instead of a padlock.
- The connect button's planets move on their own orbits, each at its own pace.
- OpenWrt: tidier Routing, Devices and Settings pages; the rule text editor grows with the list, and the rule table shows where traffic goes in one coloured label.

## 1.11.2

- OpenWrt: routing rules can be edited as text, one rule per line (`domain(geosite:ru-blocked)->proxy`), next to the form; errors show by line before saving. Rules can also match protocols such as bittorrent. The phone and computer apps are unchanged.

## 1.11.1

- OpenWrt: updating no longer needs 25 MB free when sing-box is already installed (2 MB is enough), downloads go through curl so an update no longer stops silently when github.com is slow to answer, and the overview says why the last update failed instead of offering it again silently.

## 1.11.0

- Log in to the We1ssBoard client portal (panel 1.11.0+) with a login and password instead of a link: the app keeps only a device token, keys turned off in the portal leave the list, a signed-out device shows "Login needed" with Log in again, and deleting the group signs the device out. The desktop shows in the portal under the computer's name.

## 1.10.1

- Tablets and wide windows: the app rotates with the screen instead of running in a phone-sized window, and lays the home screen out in two columns in landscape.
- OpenWrt: the Routing page opens again when a rule stores its domains or subnets as a uci list, and the rule editor shows the chosen services, presets and group servers as checkboxes on every LuCI theme (it showed them as unticked switches on proton2025, and "null" under Matches).

## 1.10.0

- A connect button that shows its state in motion, Onest type, smoother controls.
- Background mode: on Android the VPN comes back by itself after the system kills the app (also as Always-on VPN) and Settings lifts battery restrictions; on the desktop closing the window keeps the VPN running in the tray.
- Ad blocking and "Russian sites directly" no longer break the connection when GitHub release downloads fail: rule files come from raw.githubusercontent.com, and without them the VPN connects and warns. Ads are also blocked in DNS. QR codes are read again in release builds.
- OpenWrt: sing-box no longer dies at start when GitHub is unreachable — the client downloads the lists itself, keeps them on flash and fetches missing ones through the tunnel; a pasted subscription URL becomes a subscription; the blocked-in-Russia rule is on after install; no hourly Xray download when it cannot fit on the flash.

## 1.9.3

- OpenWrt: REALITY servers on Xray 26.9.8+ panels work through a local Xray, downloaded on first use; Hysteria2, TUIC and WebSocket work against the panel's Xray; delay test results; a warning when selective mode sends nothing through the tunnel; translated LuCI warnings; diagnostics after podkop.

## 1.9.2

- geosite:/geoip: categories in routing rules on every client: "Own rules" (through VPN, directly, block) on Android and desktop, a Categories field on the router. The router reads the same data as runetfreedom .srs rule-sets, and the apps now take geosite.dat from runetfreedom too, so ru-blocked and the other Russian categories work everywhere.

## 1.9.1

- OpenWrt: other clients (podkop, Passwall, Passwall2, OpenClash, Nikki, https-dns-proxy) no longer block the install; installing and Connect stop the active ones and turn off their autostart instead of requiring their removal, and the overview says what was stopped.

## 1.9.0

- OpenWrt 24.10 and 25.12 client (`.ipk` and `.apk`) on the feed's sing-box: subscriptions and keys, the Auto balancer with pinning without a restart, routing by lists (community services, presets, domains, subnets, remote lists), global mode, per-device and VPN-interface rules, LuCI pages in Russian and English, one-line installer.
- New documentation site with search, in Russian and English, linked with the panel docs.
- Versions now follow the We1ssBoard panel's MAJOR.MINOR.

## 1.2.0

- Subscription screen: traffic, expiry, the panel page, copy link, refresh, servers.
- Telegram proxies from the subscription (Web Proxy, MTProto) open in Telegram from the app.
- Windows: country flags instead of letters; tab labels no longer cut off on the desktop.

## 1.1.0

- Desktop apps for Windows (installer) and Linux: the same screens, connected through the system proxy (SOCKS5 127.0.0.1:10808, HTTP 127.0.0.1:10809), in-app updates.
- One release now carries the APKs and the desktop builds.

## 1.0.1

- Delay measured to the server itself by default (TCP, ICMP for Hysteria2), also while connected; the full test through the server stays as an option.
- Dialogs and menus in the app's own style.
- Design closer to the panel: W mark, bordered cards, stats strip.

## 1.0.0

- Automatic server choice by lowest delay or round robin.
- Exit IP with its middle hidden (tap to show).
- Key groups; update and remove menus for groups and subscriptions.
- Russian by default, English switch; system, light, dark and AMOLED themes; panel colour presets.
- In-app updates from GitHub releases.
- Long-pressing the quick settings tile opens the app.
- Documentation site in Russian and English.

## 0.0.2 (test build)

- Tabs UI; live ping, automatic choice, speed, exit IP and country through an in-process bridge.
- Per-app routing; Russian-direct and ad-block presets; DNS, DoH, IPv6, TLS fragmentation, mux.
- QR import, copy share link, quick settings tile, subscription auto-update; per-ABI APKs.

## 0.0.1

- First build on Xray-core with subscriptions, share links and the Reality fix.
