#!/usr/bin/env bash
# Builds dist/we1ssconnect-desktop-<version>-macos-universal.dmg for Intel and Apple processors.
# With ASC_KEY_ID, ASC_ISSUER_ID and ASC_KEY_P8 too, Apple checks the result (notarization), and it
# opens on any Mac without a warning.
# Runs on macOS with Xcode 26 or newer, Python 3.11 or newer, Go, Rust and the exported screens (npm run desktop:web). APPLE_IDENTITY names a
# paid signing identity; without it the app gets an ad-hoc signature, which Apple processors need.
set -euo pipefail

version="$1"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$root/rust/target/macos"
app="$work/image/We1ssConnect.app"
rm -rf "$work" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$root/dist"

# What Go 1.27 runs on.
export MACOSX_DEPLOYMENT_TARGET=13.0
for arch in arm64 amd64; do
  (cd "$root/core" && GOOS=darwin GOARCH=$arch CGO_ENABLED=0 go build -trimpath -ldflags "-s -w" \
    -o "$work/core-$arch" ./cmd/we1ssconnect-core)
done
lipo -create -output "$app/Contents/MacOS/we1ssconnect-core" "$work/core-arm64" "$work/core-amd64"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  (cd "$root/rust" && cargo build --release -p we1ssconnect --target "$target")
done
lipo -create -output "$app/Contents/MacOS/we1ssconnect" \
  "$root"/rust/target/{aarch64,x86_64}-apple-darwin/release/we1ssconnect

icons="$work/icon.iconset" && mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size "$root/assets/icon.png" --out "$icons/icon_${size}x${size}.png" > /dev/null
  double=$((size * 2))
  sips -z $double $double "$root/assets/icon.png" --out "$icons/icon_${size}x${size}@2x.png" > /dev/null
done
# macOS 26 draws its own shape and light around an icon made of layers; older systems use the .icns.
xcrun actool "$root/rust/desktop/icons/We1ssConnect.icon" --compile "$app/Contents/Resources" --app-icon We1ssConnect \
  --platform macosx --target-device mac --minimum-deployment-target 26.0 \
  --output-partial-info-plist "$work/icon.plist" --output-format human-readable-text --errors --warnings
test -f "$app/Contents/Resources/Assets.car"
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

cat > "$app/Contents/Info.plist" << PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>We1ssConnect</string>
  <key>CFBundleDisplayName</key><string>We1ssConnect</string>
  <key>CFBundleIdentifier</key><string>com.we1bschatten.we1ssconnect</string>
  <key>CFBundleExecutable</key><string>we1ssconnect</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleIconName</key><string>We1ssConnect</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleLocalizations</key><array><string>ru</string><string>en</string></array>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

sign=(codesign --force --sign "${APPLE_IDENTITY:--}")
[[ -n "${APPLE_IDENTITY:-}" ]] && sign+=(--options runtime --timestamp)
"${sign[@]}" "$app/Contents/MacOS/we1ssconnect-core"
"${sign[@]}" "$app"
codesign --verify --deep --strict "$app"

# Waits for Apple's verdict on an archive or a disk image; a refusal comes with its reasons.
notarize() {
  local answer id key="$work/key.p8"
  (umask 077 && printf '%s\n' "$ASC_KEY_P8" > "$key")
  local login=(--key "$key" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID")
  answer="$(xcrun notarytool submit "$1" "${login[@]}" --wait --output-format json)" || true
  echo "$answer"
  id="$(jq -r .id <<< "$answer")"
  if [[ "$(jq -r .status <<< "$answer")" != Accepted ]]; then
    xcrun notarytool log "$id" "${login[@]}" || true
    rm -f "$key"
    return 1
  fi
  rm -f "$key"
}
if [[ -n "${APPLE_IDENTITY:-}" && -n "${ASC_KEY_P8:-}" ]]; then
  ditto -c -k --keepParent "$app" "$work/app.zip"
  notarize "$work/app.zip"
  xcrun stapler staple "$app"
fi

dmg="$root/dist/we1ssconnect-desktop-$version-macos-universal.dmg"
python3 -m venv "$work/venv"
"$work/venv/bin/pip" install --quiet --disable-pip-version-check dmgbuild==2.0.0
rm -f "$dmg"
"$work/venv/bin/dmgbuild" -s "$root/scripts/dmg/settings.py" -D app="$app" \
  -D background="$root/scripts/dmg/background.png" We1ssConnect "$dmg"
if [[ -n "${APPLE_IDENTITY:-}" && -n "${ASC_KEY_P8:-}" ]]; then
  codesign --sign "$APPLE_IDENTITY" --timestamp "$dmg"
  notarize "$dmg"
  xcrun stapler staple "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose "$dmg"
  spctl --assess --type execute --verbose "$app"
fi
ls -l "$dmg"
