#!/usr/bin/env bash
# macOS: Dagger workspace checks + native Xcode build on this machine (no remote Mac, no nested VM).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.context/bin:${HOME}/.local/bin:${PATH}"
export DAGGER_NO_NAG="${DAGGER_NO_NAG:-1}"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: macOS only." >&2
  exit 1
fi

if ! command -v dagger >/dev/null; then
  echo "error: install Dagger: ./script/install_dagger_gha.sh" >&2
  exit 1
fi

echo "Dagger workspace checks (warp-macos)..."
dagger check --warp-macos

echo "Native macOS build..."
exec "$ROOT/script/build_warp_macos_host.sh"