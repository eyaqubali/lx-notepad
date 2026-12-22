#!/usr/bin/env bash
set -euo pipefail

REPO="eyaqubali/lx-notepad"
API_URL="https://api.github.com/repos/${REPO}/releases/latest"

echo "Checking latest Lx Notepad release from github.com/${REPO}..."

if ! command -v curl >/dev/null 2>&1; then
    echo "Error: curl is required. Install it with: sudo apt install curl"
    exit 1
fi
if ! command -v apt >/dev/null 2>&1; then
    echo "Error: This installer is for Ubuntu/Debian (.deb)."
    echo "Download the latest release manually from: https://github.com/${REPO}/releases/latest"
    exit 1
fi

ARCH="$(dpkg --print-architecture)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

RELEASE_JSON="$(curl -fsSL "${API_URL}")"
DEB_URL="$(printf '%s\n' "${RELEASE_JSON}" | grep -oE "https://github\.com/${REPO}/releases/download/[^\"]+_(${ARCH})\.deb" | head -n 1 || true)"
SUMS_URL="$(printf '%s\n' "${RELEASE_JSON}" | grep -oE "https://github\.com/${REPO}/releases/download/[^\"]+/SHA256SUMS\.txt" | head -n 1 || true)"

if [[ -z "${DEB_URL}" ]]; then
    echo "Error: No .deb asset found for architecture '${ARCH}'."
    echo "Check releases at: https://github.com/${REPO}/releases/latest"
    exit 1
fi

DEB_FILE="$(basename "${DEB_URL}")"
echo "Downloading ${DEB_FILE}..."
curl -fsSL "${DEB_URL}" -o "${TMP_DIR}/${DEB_FILE}"

if [[ -n "${SUMS_URL}" ]] && command -v sha256sum >/dev/null 2>&1; then
    echo "Verifying SHA-256 checksum..."
    curl -fsSL "${SUMS_URL}" -o "${TMP_DIR}/SHA256SUMS.txt"
    (cd "${TMP_DIR}" && grep " ${DEB_FILE}\$" SHA256SUMS.txt | sha256sum -c -)
else
    echo "Warning: SHA256SUMS.txt not found; skipping checksum verification."
fi

echo "Installing ${DEB_FILE}..."
sudo apt install -y "${TMP_DIR}/${DEB_FILE}"

echo ""
echo "Lx Notepad installed successfully!"
echo "Launch it from your applications menu or run: lx-notepad"
