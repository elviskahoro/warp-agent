#!/usr/bin/env bash
# macOS: optional Dagger check + native bundle (warp.dmg).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.context/bin:${HOME}/.local/bin:${PATH}"
export DAGGER_NO_NAG="${DAGGER_NO_NAG:-1}"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: macOS only." >&2
  exit 1
fi

if [ "${DAGGER_RUN_CHECK:-0}" = "1" ] && command -v dagger >/dev/null; then
  if [ -n "${DAGGER_CLOUD_TOKEN:-}" ]; then
    export DAGGER_ENGINE="${DAGGER_ENGINE:-cloud}"
  fi
  echo "Dagger workspace checks (warp-macos)..."
  dagger check --warp-macos
fi

echo "Building warp.dmg..."
exec "$ROOT/script/build_warp_macos_host.sh"