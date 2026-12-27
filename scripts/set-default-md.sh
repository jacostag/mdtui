#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_BASE="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
DESKTOP_SRC="${REPO_ROOT}/packaging/mdtui.desktop"
DESKTOP_DST="${APP_DIR}/mdtui.desktop"

unset_default() {
  rm -f "${DESKTOP_DST}"
  rm -f "${ICON_BASE}/256x256/apps/mdtui.png"
  rm -f "${ICON_BASE}/64x64/apps/mdtui.png"
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" || true
  fi
  echo "Removed mdtui.desktop and icons from ${XDG_DATA_HOME:-$HOME/.local/share}."
  echo "You may set another default with: xdg-mime default <app>.desktop text/markdown"
}

if [[ "${1:-}" == "--unset" ]]; then
  unset_default
  exit 0
fi

if [[ ! -f "${DESKTOP_SRC}" ]]; then
  echo "Error: ${DESKTOP_SRC} not found." >&2
  exit 1
fi

mkdir -p "${APP_DIR}" "${ICON_BASE}/256x256/apps" "${ICON_BASE}/64x64/apps"

cp "${DESKTOP_SRC}" "${DESKTOP_DST}"
if [[ -f "${REPO_ROOT}/assets/icons/mdtui-256.png" ]]; then
  cp "${REPO_ROOT}/assets/icons/mdtui-256.png" "${ICON_BASE}/256x256/apps/mdtui.png"
fi
if [[ -f "${REPO_ROOT}/assets/icons/mdtui-64.png" ]]; then
  cp "${REPO_ROOT}/assets/icons/mdtui-64.png" "${ICON_BASE}/64x64/apps/mdtui.png"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${APP_DIR}" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "${ICON_BASE}" >/dev/null 2>&1 || true
fi

if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default mdtui.desktop text/markdown
  xdg-mime default mdtui.desktop text/x-markdown
  echo "Set Mdtui as the default application for Markdown files (text/markdown, text/x-markdown)."
else
  echo "Installed mdtui.desktop and icons, but 'xdg-mime' was not found."
  echo "Install xdg-utils and run: xdg-mime default mdtui.desktop text/markdown"
fi
