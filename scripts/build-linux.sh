#!/usr/bin/env bash
# Builds the Linux program inside Ubuntu 22.04, so that it runs there and on anything newer: a
# build on a newer system asks for its newer glibc. Runs in a container with the repository at /src;
# WE1SSCONNECT_EMBED_CORE names the built Xray helper.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q --no-install-recommends ca-certificates curl build-essential pkg-config \
  libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.1
. "$HOME/.cargo/env"

cd /src/rust
CARGO_TARGET_DIR=/src/rust/target/jammy cargo build --release -p we1ssconnect
program=target/jammy/release/we1ssconnect
newest="$(objdump -T "$program" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)"
echo "needs $newest"
[[ "$(printf '%s\nGLIBC_2.35\n' "$newest" | sort -V | tail -1)" == GLIBC_2.35 ]]
# The cache and the next steps belong to the runner's user.
chown -R "$(stat -c %u:%g /src)" target/jammy
