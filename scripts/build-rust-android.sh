#!/usr/bin/env bash
# Builds the app's logic (rust/mobile) for Android into the xray-vpn module. Needs Rust with the
# Android targets, cargo-ndk and the NDK (ANDROID_NDK_HOME). ABIS picks the ABIs.
set -euo pipefail

ABIS="${ABIS:-arm64-v8a armeabi-v7a x86_64}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/modules/xray-vpn/android/src/main/jniLibs"

targets=()
for abi in $ABIS; do targets+=(-t "$abi"); done

rm -rf "$out"
cd "$root/rust"
cargo ndk "${targets[@]}" -P 26 -o "$out" build --release --locked -p mobile
ls -l "$out"/*/
