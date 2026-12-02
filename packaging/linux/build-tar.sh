#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
BUNDLED_DIR="$ROOT_DIR/target/bundled"
OUT_DIR="${2:-$ROOT_DIR/target/dist}"

VERSION="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT_DIR/Cargo.toml" | head -n1)}"
if [[ -z "$VERSION" ]]; then
  echo "error: failed to determine version from Cargo.toml" >&2
  exit 1
fi

VST3_PATH="$BUNDLED_DIR/summertime.vst3"
CLAP_PATH="$BUNDLED_DIR/summertime.clap"
if [[ ! -d "$VST3_PATH" || ! -f "$CLAP_PATH" ]]; then
  echo "error: missing bundles in $BUNDLED_DIR (run: cargo xtask bundle summertime --release)" >&2
  exit 1
fi

PKG_NAME="summertime-${VERSION}-linux-x86_64"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/$PKG_NAME"
cp -a "$VST3_PATH" "$STAGE/$PKG_NAME/"
install -Dm755 "$CLAP_PATH" "$STAGE/$PKG_NAME/summertime.clap"
install -Dm755 "$SCRIPT_DIR/install.sh" "$STAGE/$PKG_NAME/install.sh"
install -Dm644 "$ROOT_DIR/LICENSE" "$STAGE/$PKG_NAME/LICENSE"
install -Dm644 "$ROOT_DIR/THIRD-PARTY-LICENSES.txt" "$STAGE/$PKG_NAME/THIRD-PARTY-LICENSES.txt"

mkdir -p "$OUT_DIR"
if command -v zstd >/dev/null 2>&1; then
  OUT_FILE="$OUT_DIR/${PKG_NAME}.tar.zst"
  tar -C "$STAGE" -cf - "$PKG_NAME" | zstd -f -19 -T0 -o "$OUT_FILE"
else
  OUT_FILE="$OUT_DIR/${PKG_NAME}.tar.gz"
  tar -C "$STAGE" -czf "$OUT_FILE" "$PKG_NAME"
fi
echo "created: $OUT_FILE"
