#!/usr/bin/env bash
# Gera a imagem do Hush e envia para o Docker Hub com duas tags: a versão do Cargo.toml e "latest".
#
#   ./scripts/publish-docker.sh              gera para Intel/AMD e envia
#   ./scripts/publish-docker.sh --sem-enviar  só gera no seu computador (para testar)
#
# Variáveis:
#   IMAGE=jeanweels/hush        repositório no Docker Hub
#   PLATFORMS=linux/amd64       para um NAS ARM: PLATFORMS=linux/arm64
#                               os dois: PLATFORMS=linux/amd64,linux/arm64 (ARM é bem mais lento:
#                               compila emulado)
# Antes de enviar: docker login
set -euo pipefail
cd "$(dirname "$0")/.."

IMAGE="${IMAGE:-jeanweels/hush}"
PLATFORMS="${PLATFORMS:-linux/amd64}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[ -n "$VERSION" ] || { echo "Não achei a versão no Cargo.toml" >&2; exit 1; }

if [ "${1:-}" = "--sem-enviar" ]; then
  case "$PLATFORMS" in *,*) echo "Para testar sem enviar, use uma plataforma só" >&2; exit 1 ;; esac
  OUT=(--load)
else
  OUT=(--push)
fi

echo "Imagem: $IMAGE:$VERSION e $IMAGE:latest ($PLATFORMS)"
docker buildx build \
  -f deploy/Dockerfile \
  --platform "$PLATFORMS" \
  -t "$IMAGE:$VERSION" \
  -t "$IMAGE:latest" \
  "${OUT[@]}" \
  .
echo "Pronto."
