#!/usr/bin/env bash
set -euo pipefail

REQUIRE_CHANGELOG="false"
if [[ "${1:-}" == "--require-changelog" ]]; then
  REQUIRE_CHANGELOG="true"
fi

CARGO_VER="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
if [[ -z "${CARGO_VER}" ]]; then
  echo "Failed to extract version from Cargo.toml" >&2
  exit 1
fi

LOCK_VER="$(awk '/^name = "mdtui"$/ { f=1; next } f && /^version = / { gsub(/"/, "", $3); print $3; exit }' Cargo.lock)"
FLAKE_VER="$(awk -F'"' '/version = "/ { print $2; exit }' flake.nix)"
PKGBUILD_VER="$(awk -F'=' '/^pkgver=/ { print $2; exit }' packaging/arch/PKGBUILD)"

fail=0
for pair in "Cargo.lock:${LOCK_VER}" "flake.nix:${FLAKE_VER}" "packaging/arch/PKGBUILD:${PKGBUILD_VER}"; do
  name="${pair%%:*}"
  val="${pair#*:}"
  if [[ "${val}" != "${CARGO_VER}" ]]; then
    echo "Version mismatch: Cargo.toml=${CARGO_VER} vs ${name}=${val}" >&2
    fail=1
  fi
done

if [[ "${REQUIRE_CHANGELOG}" == "true" ]]; then
  section="$(awk -v ver="v${CARGO_VER}" '
    $0 ~ "^## \\[" ver "\\]" { found=1; next }
    found && /^## \[/ { exit }
    found && NF { print }
  ' CHANGELOG.md)"
  if [[ -z "${section}" ]]; then
    echo "Missing or empty CHANGELOG.md section for [v${CARGO_VER}]" >&2
    fail=1
  fi
fi

exit "${fail}"
