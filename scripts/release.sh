#!/usr/bin/env bash
# Publica uma versão no GitHub: cria a tag vX.Y.Z (versão do Cargo.toml), envia a tag
# e cria a Release com o Hush.exe para baixar (e os binários Linux, se existirem).
#
# Antes:
#   1. Suba a versão em Cargo.toml ([workspace.package] version) e faça o commit.
#   2. ./scripts/build-windows.sh            (gera target-win/Hush.exe)
#   3. ./scripts/build-linux.sh              (opcional: target-linux/hush-linux-*)
#   4. gh auth login                         (uma vez)
# Depois: ./scripts/release.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TAG="v$VERSION"
[ -n "$VERSION" ] || { echo "Não achei a versão no Cargo.toml" >&2; exit 1; }
git diff --quiet && git diff --cached --quiet || { echo "Há mudanças sem commit. Faça o commit antes." >&2; exit 1; }
[ -f target-win/Hush.exe ] || { echo "Falta target-win/Hush.exe. Rode ./scripts/build-windows.sh" >&2; exit 1; }
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  echo "A tag $TAG já existe. Suba a versão no Cargo.toml." >&2; exit 1
fi

files=("target-win/Hush.exe#Hush $VERSION para Windows (64 bits)")
for f in target-linux/hush-linux-amd64 target-linux/hush-linux-arm64; do
  [ -f "$f" ] && files+=("$f")
done

# envia o commit para o branch que este acompanha no GitHub (main, se não acompanhar nenhum)
REMOTE_BRANCH="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null | sed 's#^origin/##' || true)"
git push origin "HEAD:${REMOTE_BRANCH:-main}"
git tag -a "$TAG" -m "Hush $VERSION"
git push origin "$TAG"
gh release create "$TAG" "${files[@]}" --title "Hush $VERSION" --generate-notes
echo "Release $TAG publicada."
