#!/usr/bin/env bash
# Builds the Windows exe (tray app) inside a Linux container with MinGW.
# Output: target-win/Hush.exe
set -euo pipefail
cd "$(dirname "$0")/.."
(cd web && npm run build)
MSYS_NO_PATHCONV=1 docker run --rm --dns 1.1.1.1 \
  -v "$(pwd -W 2>/dev/null || pwd)":/w \
  -v addns-cargo-registry:/usr/local/cargo/registry \
  -v addns-target-win:/target \
  -e CARGO_TARGET_DIR=/target \
  -e CARGO_TERM_COLOR=never \
  -w /w rust:1 bash -c '
    set -e
    apt-get update -qq >/dev/null
    apt-get install -y -qq gcc-mingw-w64-x86-64 >/dev/null
    rustup target add x86_64-pc-windows-gnu >/dev/null 2>&1
    cargo build --release -p addns --target x86_64-pc-windows-gnu
    mkdir -p /w/target-win
    cp /target/x86_64-pc-windows-gnu/release/addns.exe /w/target-win/Hush.exe
  '
ls -la target-win/Hush.exe
