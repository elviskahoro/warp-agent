#!/usr/bin/env bash
# Build Warp OSS .app on RWX macOS runners (see .rwx/warp-macos-build.yml).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [ -z "${RWX_ACCESS_TOKEN:-}" ] && [ -n "${RWX_ACCESS_TOKEN_ELVISKAHORO:-}" ]; then
  export RWX_ACCESS_TOKEN="$RWX_ACCESS_TOKEN_ELVISKAHORO"
fi
if [ -z "${RWX_ACCESS_TOKEN:-}" ]; then
  echo "Set RWX_ACCESS_TOKEN (or RWX_ACCESS_TOKEN_ELVISKAHORO)." >&2
  exit 1
fi

DEF="$ROOT/.rwx/warp-macos-build.yml"
rwx lint "$DEF"

MACOS_VERSION="${MACOS_VERSION:-26}"
FEATURES="${WARP_BUILD_FEATURES:-fast_dev}"

echo "Starting RWX Warp macOS build (macos-version=$MACOS_VERSION, features=$FEATURES)..."
rwx run "$DEF" \
  --target build-warp-oss \
  --wait \
  --fail-fast \
  --title "warp-oss macOS build" \
  --init "macos-version=$MACOS_VERSION" \
  --init "features=$FEATURES" \
  --init "channel=oss"