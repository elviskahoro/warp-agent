#!/usr/bin/env bash
# macOS Warp .app: Dagger checks + host build (GHA macos-* or local Mac).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: macOS only (use GitHub Actions workflow warp-macos-preview on macos-15)." >&2
  exit 1
fi
exec "$ROOT/script/build_warp_macos_gha.sh" "$@"