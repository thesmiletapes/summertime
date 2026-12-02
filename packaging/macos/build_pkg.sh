#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_DIR="${2:-$ROOT_DIR/target/dist}"

VERSION="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT_DIR/Cargo.toml" | head -n1)}"
if [[ -z "$VERSION" ]]; then
  echo "error: failed to determine version from Cargo.toml" >&2
  exit 1
fi

if [[ -d "$ROOT_DIR/target/universal-macos/summertime.vst3" && -d "$ROOT_DIR/target/universal-macos/summertime.clap" ]]; then
  BUNDLED_DIR="$ROOT_DIR/target/universal-macos"
else
  BUNDLED_DIR="$ROOT_DIR/target/bundled"
fi

VST3_PATH="$BUNDLED_DIR/summertime.vst3"
CLAP_PATH="$BUNDLED_DIR/summertime.clap"
if [[ ! -d "$VST3_PATH" || ! -d "$CLAP_PATH" ]]; then
  echo "error: missing macOS bundles in $BUNDLED_DIR (run: cargo xtask universal-macos)" >&2
  exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/vst3-root" "$STAGE/clap-root" "$STAGE/resources"
ditto "$VST3_PATH" "$STAGE/vst3-root/summertime.vst3"
ditto "$CLAP_PATH" "$STAGE/clap-root/summertime.clap"
cp "$ROOT_DIR/LICENSE" "$STAGE/resources/LICENSE"

disable_relocation() {
  local root="$1"
  local plist="$2"
  pkgbuild --analyze --root "$root" "$plist"
  if /usr/libexec/PlistBuddy -c "Print :0:BundleIsRelocatable" "$plist" >/dev/null 2>&1; then
    /usr/libexec/PlistBuddy -c "Set :0:BundleIsRelocatable false" "$plist"
  fi
}

disable_relocation "$STAGE/vst3-root" "$STAGE/vst3-component.plist"
disable_relocation "$STAGE/clap-root" "$STAGE/clap-component.plist"

pkgbuild \
  --root "$STAGE/vst3-root" \
  --component-plist "$STAGE/vst3-component.plist" \
  --identifier "com.thesmiletapes.summertime.vst3.pkg" \
  --version "$VERSION" \
  --install-location "/Library/Audio/Plug-Ins/VST3" \
  "$STAGE/summertime-vst3.pkg"

pkgbuild \
  --root "$STAGE/clap-root" \
  --component-plist "$STAGE/clap-component.plist" \
  --identifier "com.thesmiletapes.summertime.clap.pkg" \
  --version "$VERSION" \
  --install-location "/Library/Audio/Plug-Ins/CLAP" \
  "$STAGE/summertime-clap.pkg"

sed "s/__VERSION__/$VERSION/g" "$SCRIPT_DIR/Distribution.xml" > "$STAGE/Distribution.xml"

mkdir -p "$OUT_DIR"
OUT_FILE="$OUT_DIR/summertime-${VERSION}-macos-universal.pkg"
productbuild \
  --distribution "$STAGE/Distribution.xml" \
  --resources "$STAGE/resources" \
  --package-path "$STAGE" \
  "$OUT_FILE"

echo "created: $OUT_FILE"
