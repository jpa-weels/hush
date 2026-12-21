#!/usr/bin/env bash
# Runs cargo inside a Linux container (needed for C deps like SQLite/ring on this Windows box).
# Usage: scripts/cargo-linux.sh test -p addns
set -euo pipefail
cd "$(dirname "$0")/.."
MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$(pwd -W 2>/dev/null || pwd)":/w \
  -v addns-cargo-registry:/usr/local/cargo/registry \
  -v addns-target:/target \
  -e CARGO_TARGET_DIR=/target \
  -e CARGO_TERM_COLOR=never \
  -w /w rust:1 cargo "$@"
