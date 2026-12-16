#!/usr/bin/env bash
# Builds Xray (core/) and the app's logic (rust/mobile) for iPhones and the simulator into the
# xray-vpn module. Needs macOS with Xcode, Go and Rust.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/modules/xray-vpn/ios/Frameworks"
rm -rf "$out" && mkdir -p "$out"
export IPHONEOS_DEPLOYMENT_TARGET=16.4

cd "$root/core"
mobile="$(go list -m -f '{{.Version}}' golang.org/x/mobile)"
go install "golang.org/x/mobile/cmd/gomobile@$mobile" "golang.org/x/mobile/cmd/gobind@$mobile"
export PATH="$(go env GOPATH)/bin:$PATH"
gomobile init
gomobile bind -target ios,iossimulator -iosversion 16.4 -trimpath \
  -ldflags="-checklinkname=0 -s -w -buildid=" -o "$out/We1ssCore.xcframework" . github.com/xtls/libxray

cd "$root/rust"
libraries=()
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  rustup target add "$target"
  cargo rustc --release --locked -p mobile --lib --crate-type staticlib --target "$target"
  library="target/$target/release/libwe1ssconnect.a"
  libraries+=(-library "$library" -headers "$root/modules/xray-vpn/ios/rust")
done
xcodebuild -create-xcframework "${libraries[@]}" -output "$out/We1ssRust.xcframework"
du -sh "$out"/*
