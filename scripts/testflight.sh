#!/usr/bin/env bash
# Archives the generated Xcode project, signs it with Apple's cloud certificate and uploads it to
# TestFlight. Runs on macOS after ios-add-tunnel.rb and pod install, with the ASC_* secrets.
set -euo pipefail

TEAM=2HC8X93242
root="$(cd "$(dirname "$0")/.." && pwd)"
entitlements="$root/modules/xray-vpn/ios/Tunnel/Tunnel.entitlements"
work="$(mktemp -d)" && trap 'rm -rf "$work"' EXIT
archive="$work/We1ssConnect.xcarchive"
key="$work/key.p8"
(umask 077 && printf '%s\n' "$ASC_KEY_P8" > "$key")

# Shows the last line of the log every minute, so a slow build does not look like a stuck one.
run() {
  echo "$(date +%T) $1 $2"
  "$@" > "$work/log" 2>&1 &
  local pid=$! seconds=0
  while kill -0 "$pid" 2> /dev/null; do
    sleep 5 && seconds=$((seconds + 5))
    ((seconds % 60)) || echo "$(date +%T) $(wc -l < "$work/log") lines: $(tail -1 "$work/log" | cut -c1-160)"
  done
  wait "$pid" && return
  grep -nE -A6 'error:|Undefined symbols|FAILED' "$work/log" | cut -c1-400 | tail -120
  exit 1
}

run xcodebuild archive -workspace "$root/ios/We1ssConnect.xcworkspace" -scheme We1ssConnect \
  -configuration Release -destination 'generic/platform=iOS' -archivePath "$archive" CODE_SIGNING_ALLOWED=NO

# The export takes the entitlements from the signature that is already there.
app="$(ls -d "$archive"/Products/Applications/*.app)"
codesign --force --sign - --entitlements "$entitlements" "$app/PlugIns/Tunnel.appex"
codesign --force --sign - --entitlements "$entitlements" "$app"

cat > "$work/export.plist" << PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>upload</string>
  <key>teamID</key><string>$TEAM</string>
  <key>signingStyle</key><string>automatic</string>
  <key>manageAppVersionAndBuildNumber</key><false/>
</dict>
</plist>
PLIST
run xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$work/export.plist" \
  -exportPath "$work/export" -allowProvisioningUpdates \
  -authenticationKeyPath "$key" -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID"
grep -E 'EXPORT SUCCEEDED|Upload succeeded' "$work/log"
