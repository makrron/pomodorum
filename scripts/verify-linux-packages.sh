#!/usr/bin/env bash
set -euo pipefail

RELEASE_TAG="${1:-${RELEASE_TAG:-}}"
ASSETS_DIR="${2:-release-out}"

if [ ! -d "$ASSETS_DIR" ]; then
  echo "Error: ASSETS_DIR does not exist: ${ASSETS_DIR}" >&2
  exit 1
fi

shopt -s nullglob
RPM_FILES=("${ASSETS_DIR%/}"/*.rpm)
DEB_FILES=("${ASSETS_DIR%/}"/*.deb)

if [ "${#RPM_FILES[@]}" -ne 1 ]; then
  echo "Error: Expected exactly 1 .rpm package in ${ASSETS_DIR}, found ${#RPM_FILES[@]}." >&2
  exit 1
fi

if [ "${#DEB_FILES[@]}" -ne 1 ]; then
  echo "Error: Expected exactly 1 .deb package in ${ASSETS_DIR}, found ${#DEB_FILES[@]}." >&2
  exit 1
fi

RPM_FILE="${RPM_FILES[0]}"
DEB_FILE="${DEB_FILES[0]}"

RPM_META="$(rpm -qp --qf '%{NAME}\t%{EPOCHNUM}\t%{VERSION}\t%{RELEASE}\t%{ARCH}\n' "$RPM_FILE")"
IFS=$'\t' read -r RPM_NAME RPM_EPOCH RPM_VERSION RPM_RELEASE RPM_ARCH <<< "$RPM_META"

DEB_NAME="$(dpkg-deb -f "$DEB_FILE" Package)"
DEB_VERSION="$(dpkg-deb -f "$DEB_FILE" Version)"
DEB_ARCH="$(dpkg-deb -f "$DEB_FILE" Architecture)"

echo "[verify-linux-packages] RPM: file=$(basename "$RPM_FILE") name=${RPM_NAME} epoch=${RPM_EPOCH} version=${RPM_VERSION} release=${RPM_RELEASE} arch=${RPM_ARCH}"
echo "[verify-linux-packages] DEB: file=$(basename "$DEB_FILE") package=${DEB_NAME} version=${DEB_VERSION} arch=${DEB_ARCH}"

if [ -z "$RELEASE_TAG" ]; then
  echo "[verify-linux-packages] No RELEASE_TAG provided; skipping expected version assertion."
  exit 0
fi

SEMVER="${RELEASE_TAG#v}"
EXPECTED_LINUX_VER="${SEMVER/-/\~}"

if [ "$RPM_VERSION" != "$EXPECTED_LINUX_VER" ]; then
  echo "Error: RPM version mismatch in $(basename "$RPM_FILE"): expected '${EXPECTED_LINUX_VER}' (from '${RELEASE_TAG}'), got '${RPM_VERSION}' (release '${RPM_RELEASE}')." >&2
  exit 1
fi

if [ "$DEB_VERSION" = "$EXPECTED_LINUX_VER" ]; then
  :
elif [ "$DEB_VERSION" = "$SEMVER" ]; then
  echo "::warning::DEB version '${DEB_VERSION}' kept '-' instead of '~'; verify dpkg ordering against stable '${SEMVER%%-*}'."
else
  echo "Error: DEB version mismatch in $(basename "$DEB_FILE"): expected '${EXPECTED_LINUX_VER}' (or '${SEMVER}'), got '${DEB_VERSION}'." >&2
  exit 1
fi

BASE_VER="${SEMVER%%-*}"
if [ "$BASE_VER" != "0.1.0" ]; then
  if ! dpkg --compare-versions "$RPM_VERSION" gt "0.1.0"; then
    echo "Error: RPM version '${RPM_VERSION}' is not strictly greater than legacy '0.1.0'." >&2
    exit 1
  fi
  if ! dpkg --compare-versions "$DEB_VERSION" gt "0.1.0"; then
    echo "Error: DEB version '${DEB_VERSION}' is not strictly greater than legacy '0.1.0'." >&2
    exit 1
  fi
fi

echo "[verify-linux-packages] Verified RPM (${RPM_VERSION}-${RPM_RELEASE}) and DEB (${DEB_VERSION}) against tag '${RELEASE_TAG}'."
