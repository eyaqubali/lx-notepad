#!/usr/bin/env bash
set -euo pipefail

APP="lx-notepad"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${ROOT_DIR}/Cargo.toml" | head -n 1)"
if [[ -z "${VERSION}" ]]; then
    echo "Could not read version from Cargo.toml"
    exit 1
fi
ARCH="$(dpkg --print-architecture)"
PKG_DIR="${ROOT_DIR}/dist/${APP}_${VERSION}_${ARCH}"
DEB_FILE="${ROOT_DIR}/dist/${APP}_${VERSION}_${ARCH}.deb"

echo "Building release binary..."
OFFLINE_FLAG=""
if [[ "${CARGO_OFFLINE:-0}" == "1" ]]; then
    OFFLINE_FLAG="--offline"
fi
cargo build --release ${OFFLINE_FLAG} --locked --manifest-path "${ROOT_DIR}/Cargo.toml"

echo "Preparing Debian package layout in ${PKG_DIR}..."
rm -rf "${PKG_DIR}" "${DEB_FILE}"
mkdir -p \
    "${PKG_DIR}/DEBIAN" \
    "${PKG_DIR}/usr/bin" \
    "${PKG_DIR}/usr/share/applications" \
    "${PKG_DIR}/usr/share/icons/hicolor/256x256/apps" \
    "${PKG_DIR}/usr/share/icons/hicolor/128x128/apps" \
    "${PKG_DIR}/usr/share/icons/hicolor/48x48/apps" \
    "${PKG_DIR}/usr/share/doc/${APP}"
chmod 0755 "${PKG_DIR}" "${PKG_DIR}/DEBIAN"

install -m 0755 "${ROOT_DIR}/target/release/${APP}" "${PKG_DIR}/usr/bin/${APP}"
install -m 0644 "${ROOT_DIR}/data/com.progomon.LxNotepad.desktop" \
    "${PKG_DIR}/usr/share/applications/com.progomon.LxNotepad.desktop"
mkdir -p "${PKG_DIR}/usr/share/metainfo"
install -m 0644 "${ROOT_DIR}/data/com.progomon.LxNotepad.metainfo.xml" \
    "${PKG_DIR}/usr/share/metainfo/com.progomon.LxNotepad.metainfo.xml"
install -m 0644 "${ROOT_DIR}/SECURITY.md" "${PKG_DIR}/usr/share/doc/${APP}/SECURITY.md"

# Resize icon for hicolor theme if Pillow is available; otherwise install original PNG.
if python3 -c "from PIL import Image" 2>/dev/null; then
    python3 - "${ROOT_DIR}/data/icons/com.progomon.LxNotepad.png" "${PKG_DIR}/usr/share/icons/hicolor" <<'PY'
import sys
from pathlib import Path
from PIL import Image

src = Path(sys.argv[1])
base = Path(sys.argv[2])
img = Image.open(src).convert("RGBA")
for size in (256, 128, 48):
    resized = img.resize((size, size), Image.Resampling.LANCZOS)
    out = base / f"{size}x{size}" / "apps" / "com.progomon.LxNotepad.png"
    resized.save(out, format="PNG", optimize=True)
PY
else
    mkdir -p "${PKG_DIR}/usr/share/icons/hicolor/512x512/apps"
    install -m 0644 "${ROOT_DIR}/data/icons/com.progomon.LxNotepad.png" \
        "${PKG_DIR}/usr/share/icons/hicolor/512x512/apps/com.progomon.LxNotepad.png"
fi

# Compute exact shared-library runtime dependencies via dpkg-shlibdeps.
DEPS_RAW="$(cd "${ROOT_DIR}" && dpkg-shlibdeps -O -e"${PKG_DIR}/usr/bin/${APP}" 2>/dev/null | sed -n 's/^shlibs:Depends=//p' || true)"
if [[ -z "${DEPS_RAW}" ]]; then
    DEPS_RAW="libgtk-4-1, libadwaita-1-0, libgtksourceview-5-0, libssl3t64 | libssl3, libc6"
fi

INSTALLED_SIZE="$(du -sk "${PKG_DIR}/usr" | awk '{print $1}')"

cat > "${PKG_DIR}/DEBIAN/control" <<EOF
Package: ${APP}
Version: ${VERSION}
Section: editors
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_SIZE}
Maintainer: Progomon (eyaqubali) <https://progomon.com>
Homepage: https://progomon.com
Depends: ${DEPS_RAW}
Recommends: gnome-keyring | org.freedesktop.secrets, hunspell, xdg-utils
Description: Lx Notepad by Progomon — Secure offline plain-text notes for Linux
 Lx Notepad (by Progomon, developed by eyaqubali) is a fast, lightweight,
 offline plain-text notes app built with Rust, GTK4, libadwaita, GtkSourceView 5,
 and SQLCipher. Supports 58 plain-text formats, 15 dotfiles, optional Argon2id +
 XChaCha20-Poly1305 vault encryption, smart lists, regex search/replace,
 UTF-16/Windows-1252 files, and encrypted backups.
EOF

cat > "${PKG_DIR}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
EOF
chmod 0755 "${PKG_DIR}/DEBIAN/postinst"

cat > "${PKG_DIR}/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
EOF
chmod 0755 "${PKG_DIR}/DEBIAN/postrm"

echo "Building ${DEB_FILE} with xz compression..."
find "${PKG_DIR}" -type d -exec chmod 0755 {} +
find "${PKG_DIR}/usr/share/icons" -type f -exec chmod 0644 {} +
dpkg-deb --build --root-owner-group -Zxz "${PKG_DIR}" "${DEB_FILE}"
rm -rf "${PKG_DIR}"

echo "Done!"
ls -lh "${ROOT_DIR}/target/release/${APP}" "${DEB_FILE}"
dpkg-deb --info "${DEB_FILE}"
