#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-}"
BIN_PATH="${2:-target/x86_64-unknown-linux-gnu/release/mdtui}"
OUT_DIR="${3:-release-packages}"

if [[ -z "${VERSION}" ]]; then
  echo "Usage: $0 <version> [binary-path] [out-dir]" >&2
  exit 1
fi

if [[ ! -x "${BIN_PATH}" ]]; then
  echo "Binary not found or not executable: ${BIN_PATH}" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
APPDIR="${PWD}/AppDir"
TOOLS_DIR="${PWD}/appimage-tools"

rm -rf "${APPDIR}"
mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/icons/hicolor/256x256/apps" \
  "${APPDIR}/usr/share/icons/hicolor/64x64/apps" \
  "${OUT_DIR}" \
  "${TOOLS_DIR}"

install -Dm755 "${BIN_PATH}" "${APPDIR}/usr/bin/mdtui"
install -Dm644 "${REPO_ROOT}/packaging/mdtui.desktop" "${APPDIR}/usr/share/applications/mdtui.desktop"
install -Dm644 "${REPO_ROOT}/assets/icons/mdtui-256.png" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/mdtui.png"
install -Dm644 "${REPO_ROOT}/assets/icons/mdtui-64.png" "${APPDIR}/usr/share/icons/hicolor/64x64/apps/mdtui.png"

if [[ ! -x "${TOOLS_DIR}/linuxdeploy-x86_64.AppImage" ]]; then
  curl -fsSL -o "${TOOLS_DIR}/linuxdeploy-x86_64.AppImage" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage"
  chmod +x "${TOOLS_DIR}/linuxdeploy-x86_64.AppImage"
fi

export APPIMAGE_EXTRACT_AND_RUN=1
export VERSION="${VERSION}"

"${TOOLS_DIR}/linuxdeploy-x86_64.AppImage" \
  --appdir "${APPDIR}" \
  --desktop-file "${APPDIR}/usr/share/applications/mdtui.desktop" \
  --icon-file "${APPDIR}/usr/share/icons/hicolor/256x256/apps/mdtui.png" \
  --output appimage

OUT_FILE="${OUT_DIR}/mdtui-${VERSION}-x86_64.AppImage"
GENERATED="$(find . -maxdepth 1 -name 'Mdtui*.AppImage' -o -maxdepth 1 -name 'mdtui*.AppImage' | head -n 1)"
if [[ -z "${GENERATED}" ]]; then
  echo "Failed to locate generated AppImage" >&2
  exit 1
fi
mv -f "${GENERATED}" "${OUT_FILE}"
chmod +x "${OUT_FILE}"
echo "Built AppImage: ${OUT_FILE}"
