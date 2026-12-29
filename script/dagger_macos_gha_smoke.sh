#!/usr/bin/env bash
# GHA macOS: runner toolchain + dagger check --warp-macos.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.context/bin:${HOME}/.local/bin:${PATH}"
export DAGGER_NO_NAG="${DAGGER_NO_NAG:-1}"

command -v dagger >/dev/null || { echo "error: dagger CLI missing" >&2; exit 1; }

echo "== runner =="
uname -sm
xcode-select -p
xcodebuild -version | head -2

echo "== dagger =="
dagger version
dagger check --warp-macos