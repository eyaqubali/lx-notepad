#!/usr/bin/env bash
set -euo pipefail

APP="lx-notepad"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${ROOT_DIR}/Cargo.toml" | head -n 1)"
if [[ -z "${VERSION}" ]]; then
    echo "Could not read version from Cargo.toml"
    exit 1
fi
ARCH="$(uname -m)"
APPDIR="${ROOT_DIR}/dist/LxNotepad.AppDir"
OUT="${ROOT_DIR}/dist/LxNotepad-${VERSION}-${ARCH}.AppImage"

if ! command -v appimagetool >/dev/null 2>&1; then
    echo "appimagetool not found in PATH."
    echo "Download it from https://github.com/AppImage/appimagetool/releases and re-run this script."
    exit 1
fi

echo "Building optimized release binary..."
OFFLINE_FLAG=""
if [[ "${CARGO_OFFLINE:-0}" == "1" ]]; then
    OFFLINE_FLAG="--offline"
fi
cargo build --release ${OFFLINE_FLAG} --locked --manifest-path "${ROOT_DIR}/Cargo.toml"

rm -rf "${APPDIR}" "${OUT}"
mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/share/applications" "${APPDIR}/usr/share/icons/hicolor/256x256/apps"

install -m 0755 "${ROOT_DIR}/target/release/${APP}" "${APPDIR}/usr/bin/${APP}"
install -m 0644 "${ROOT_DIR}/data/com.progomon.LxNotepad.desktop" "${APPDIR}/com.progomon.LxNotepad.desktop"
install -m 0644 "${ROOT_DIR}/data/com.progomon.LxNotepad.desktop" "${APPDIR}/usr/share/applications/com.progomon.LxNotepad.desktop"

if python3 -c "from PIL import Image" 2>/dev/null; then
    python3 - "${ROOT_DIR}/data/icons/com.progomon.LxNotepad.png" "${APPDIR}/com.progomon.LxNotepad.png" <<'PY'
import sys
from PIL import Image
img = Image.open(sys.argv[1]).convert("RGBA").resize((256, 256), Image.Resampling.LANCZOS)
img.save(sys.argv[2], format="PNG", optimize=True)
PY
else
    install -m 0644 "${ROOT_DIR}/data/icons/com.progomon.LxNotepad.png" "${APPDIR}/com.progomon.LxNotepad.png"
fi
cp "${APPDIR}/com.progomon.LxNotepad.png" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/com.progomon.LxNotepad.png"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "${HERE}/usr/bin/lx-notepad" "$@"
EOF
chmod 0755 "${APPDIR}/AppRun"

echo "Packaging ${OUT}..."
ARCH="${ARCH}" appimagetool "${APPDIR}" "${OUT}"
rm -rf "${APPDIR}"
ls -lh "${OUT}"
