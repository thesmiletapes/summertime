#!/bin/sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
VST3_DIR="${HOME}/.vst3"
CLAP_DIR="${HOME}/.clap"

usage() {
  cat <<'EOF'
Usage: ./install.sh [--uninstall]

Installs or removes summertime VST3 and CLAP bundles in:
  ~/.vst3/summertime.vst3
  ~/.clap/summertime.clap
EOF
}

case "${1:-}" in
  "")
    ACTION="install"
    ;;
  --uninstall)
    ACTION="uninstall"
    ;;
  -h|--help)
    usage
    exit 0
    ;;
  *)
    echo "error: unknown option: $1" >&2
    usage >&2
    exit 1
    ;;
esac

if [ "$ACTION" = "uninstall" ]; then
  rm -rf "${VST3_DIR}/summertime.vst3"
  rm -f "${CLAP_DIR}/summertime.clap"
  echo "uninstalled summertime from ${VST3_DIR} and ${CLAP_DIR}"
  exit 0
fi

if [ -d "${SCRIPT_DIR}/summertime.vst3" ] && [ -f "${SCRIPT_DIR}/summertime.clap" ]; then
  BUNDLE_DIR="$SCRIPT_DIR"
elif [ -d "${SCRIPT_DIR}/../../target/bundled/summertime.vst3" ] && [ -f "${SCRIPT_DIR}/../../target/bundled/summertime.clap" ]; then
  BUNDLE_DIR="${SCRIPT_DIR}/../../target/bundled"
else
  echo "error: missing summertime.vst3 or summertime.clap next to install.sh" >&2
  exit 1
fi

mkdir -p "$VST3_DIR" "$CLAP_DIR"
rm -rf "${VST3_DIR}/summertime.vst3"
cp -R "${BUNDLE_DIR}/summertime.vst3" "${VST3_DIR}/summertime.vst3"
chmod -R u+rwX,go+rX,go-w "${VST3_DIR}/summertime.vst3"

cp "${BUNDLE_DIR}/summertime.clap" "${CLAP_DIR}/summertime.clap"
chmod 755 "${CLAP_DIR}/summertime.clap"

echo "installed VST3 -> ${VST3_DIR}/summertime.vst3"
echo "installed CLAP -> ${CLAP_DIR}/summertime.clap"
