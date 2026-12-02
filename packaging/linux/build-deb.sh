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

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/lib/vst3" "$STAGE/usr/lib/clap" "$STAGE/usr/share/doc/summertime"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: summertime
Version: $VERSION
Section: sound
Priority: optional
Architecture: amd64
Maintainer: thesmiletapes <https://github.com/thesmiletapes/summertime>
Depends: libc6, libgcc-s1, libgl1, libx11-6, libxcursor1, libxcb1
Description: Minimalist lo-fi VST3/CLAP audio plugin
EOF

cp -a "$VST3_PATH" "$STAGE/usr/lib/vst3/"
chmod -R u+rwX,go+rX,go-w "$STAGE/usr/lib/vst3/summertime.vst3"
install -Dm755 "$CLAP_PATH" "$STAGE/usr/lib/clap/summertime.clap"
install -Dm644 "$ROOT_DIR/LICENSE" "$STAGE/usr/share/doc/summertime/LICENSE"
install -Dm644 "$ROOT_DIR/THIRD-PARTY-LICENSES.txt" "$STAGE/usr/share/doc/summertime/THIRD-PARTY-LICENSES.txt"
INSTALLED_SIZE="$(du -sk "$STAGE/usr" | cut -f1)"
echo "Installed-Size: $INSTALLED_SIZE" >> "$STAGE/DEBIAN/control"

mkdir -p "$OUT_DIR"
OUT_FILE="$OUT_DIR/summertime_${VERSION}_amd64.deb"
dpkg-deb --build --root-owner-group "$STAGE" "$OUT_FILE"
echo "created: $OUT_FILE"
