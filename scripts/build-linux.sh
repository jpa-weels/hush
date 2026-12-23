#!/usr/bin/env bash
# Gera o binário do Hush para Linux dentro do Docker, sem instalar Rust nem Node.
#
#   ./scripts/build-linux.sh                 Intel/AMD e ARM (arm64)
#   PLATFORMS=linux/arm64 ./scripts/build-linux.sh   só ARM
#
# Saída: target-linux/hush-linux-amd64 e target-linux/hush-linux-arm64
# ARM compila emulado no PC, então demora bem mais.
set -euo pipefail
cd "$(dirname "$0")/.."
PLATFORMS="${PLATFORMS:-linux/amd64,linux/arm64}"
mkdir -p target-linux
for p in ${PLATFORMS//,/ }; do
  arch="${p#linux/}"
  echo "Gerando $p"
  docker buildx build -f deploy/Dockerfile --platform "$p" --target bin -o "type=local,dest=target-linux/$arch" .
  mv -f "target-linux/$arch/hush" "target-linux/hush-linux-$arch"
  rmdir "target-linux/$arch"
done
ls -la target-linux
