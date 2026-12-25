#!/usr/bin/env bash
# Runs on the CI emulator: the new version over the data of 1.11.5, a real connection to an Xray
# server on the runner (SERVER_LOG is its access log), and the tile with the app closed.
set -uo pipefail
pkg=com.we1bschatten.we1ssconnect
data="/data/data/$pkg"
mkdir -p smoke

fail() {
  echo "smoke FAILED: $1"
  adb exec-out screencap -p > smoke/failed.png
  adb logcat -d > smoke/logcat.txt
  adb shell cat "$data/files/log.txt" | tee smoke/log.txt
  grep -E "FATAL EXCEPTION|AndroidRuntime|UnsatisfiedLink" -A25 smoke/logcat.txt | head -80
  grep -oE '(text|content-desc)="[^"]+"' smoke/ui.xml 2>/dev/null | head -40
  exit 1
}

# The clock on the home screen often keeps uiautomator from reading it; an old answer must not count.
screen() {
  rm -f smoke/ui.xml
  adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1 && adb pull /sdcard/ui.xml smoke/ui.xml > /dev/null 2>&1
}

# Waits until the screen has the text; $2 is the number of tries.
shows() {
  for _ in $(seq "${2:-15}"); do
    screen && grep -qE "$1" smoke/ui.xml && return 0
    sleep 2
  done
  return 1
}

tap() {
  shows "(text|content-desc)=\"$1\"" 30 || return 1
  local box
  box="$(grep -oE "(text|content-desc)=\"$1\"[^>]*bounds=\"[^\"]*\"" smoke/ui.xml | head -1 | grep -oE '[0-9]+' | tail -4 | tr '\n' ' ')"
  [[ -n "$box" ]] || return 1
  read -r x1 y1 x2 y2 <<< "$box"
  adb shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

notified() {
  for _ in $(seq 20); do
    adb shell dumpsys notification --noredact | grep -A40 "pkg=$pkg" | grep -q "Подключено" && return 0
    sleep 2
  done
  return 1
}

# A request of another program: only the tunnel brings it to the server, unlike Xray's own probes.
tunnelled() {
  for _ in 1 2 3 4 5; do
    adb shell "echo | nc -w 3 8.8.4.4 $1" > /dev/null 2>&1
    grep -q "accepted tcp:8.8.4.4:$1" "$SERVER_LOG" && return 0
    sleep 2
  done
  return 1
}

adb root && sleep 3 && adb wait-for-device
adb install -r apk/*-x86_64.apk || exit 1

# What 1.11.5 left behind: a server, the choice of it and the language of the notification.
python3 - > smoke/prefs.xml <<'PY'
import json
from xml.sax.saxutils import escape
outbound = {
    "protocol": "vless", "tag": "t",
    "settings": {"address": "10.0.2.2", "port": 10443, "id": "ce8d33df-3a64-4f10-8f9b-91c3a8e0c005", "encryption": "none"},
    "streamSettings": {"network": "raw", "security": "none"},
}
state = {
    "profiles": [{"id": "p1", "name": "Старые ключи", "updatedAt": 0,
                  "servers": [{"id": "old1", "name": "Сервер из 1.11.5", "outbound": outbound}]}],
    "selectedId": "old1",
    "settings": {"language": "ru", "autoUpdate": False},
}
print("<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>")
print(f'    <string name="state.v1">{escape(json.dumps(state, ensure_ascii=False))}</string>')
print('    <string name="native.language">ru</string>\n</map>')
PY
owner="$(adb shell stat -c %u "$data" | tr -d '\r')"
adb shell mkdir -p "$data/shared_prefs"
adb push smoke/prefs.xml "$data/shared_prefs/we1ssconnect.xml" > /dev/null
adb shell chown -R "$owner:$owner" "$data/shared_prefs"
adb shell restorecon -R "$data"
adb shell appops set "$pkg" ACTIVATE_VPN allow
adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS
adb logcat -c

adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 > /dev/null
shows "Сервер из 1.11.5" 30 || fail "the server of 1.11.5 is not on the home screen"
adb exec-out screencap -p > smoke/home.png
adb shell grep -q '10.0.2.2' "$data/files/app/store.json" || fail "the data did not move"
adb shell grep -q 'state.v1' "$data/shared_prefs/we1ssconnect.xml" && fail "the old copy stayed"
echo "data of 1.11.5: OK"

# The app looks for updates as it opens: an HTTPS request from Rust. The emulator may still be
# setting up its network then, so a failed request gets two more tries.
for try in 1 2 3; do
  sleep 5
  adb shell cat "$data/files/log.txt" > smoke/start.txt 2> /dev/null
  grep -E "did not (open|start)" smoke/start.txt && fail "the data failed"
  grep "check_update: network" smoke/start.txt || break
  ((try < 3)) || fail "requests do not reach the internet"
  adb shell am force-stop "$pkg"
  adb shell rm -f "$data/files/log.txt"
  sleep 5
  adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 > /dev/null
done

tap "Подключить" || fail "no Connect button"
shows 'text="Подключено"' 40 || fail "did not connect"
sleep 8
adb exec-out screencap -p > smoke/connected.png
tunnelled 7001 || fail "other programs do not go through the tunnel"
notified || fail "no notification"
echo "connection: OK"

# The About card is at the bottom of a long list; uiautomator only sees what is on screen.
adb shell am start -a android.intent.action.VIEW -d "we1ssconnect://settings" "$pkg" > /dev/null
sleep 5
size="$(adb shell wm size | grep -oE '[0-9]+x[0-9]+' | tail -1)"
w="${size%x*}" h="${size#*x}"
for _ in 1 2 3 4 5 6; do adb shell input swipe $((w / 2)) $((h * 8 / 10)) $((w / 2)) $((h * 2 / 10)) 300; sleep 1; done
shows "Ядро Xray [0-9]+\.[0-9]+" 5 || fail "settings do not show the Xray version"
shows "Отправить журнал" 2 || fail "no log to send"
adb exec-out screencap -p > smoke/settings.png

# The window is gone, as after a reboot; the tile brings the last connection back on its own.
adb shell am force-stop "$pkg"
sleep 3
tile="$pkg/com.we1bschatten.xrayvpn.VpnTileService"
adb shell cmd statusbar add-tile "$tile"
sleep 3
adb shell cmd statusbar click-tile "$tile"
notified || fail "the tile did not connect"
tunnelled 7002 || fail "the tile's connection carries nothing"
adb shell input keyevent KEYCODE_HOME
adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 > /dev/null
shows 'text="Подключено"' 40 || fail "the opened app does not know about the tile's connection"
echo "tile: OK"

tap "Отключить" || fail "no Disconnect button"
shows 'text="Не подключено"' 10 || fail "did not disconnect"
adb logcat -d > smoke/logcat.txt
adb shell cat "$data/files/log.txt" | tee smoke/log.txt
# The tool that reads the screen crashes at times; only the app counts.
grep -A2 "FATAL EXCEPTION" smoke/logcat.txt | grep -q "Process: $pkg" && fail "crashed"
grep -E "10\.0\.2\.2|ce8d33df" smoke/log.txt && fail "the log names a server"
echo "smoke OK"
