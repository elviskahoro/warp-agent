#!/usr/bin/env bash
# CI entry: Dagger workspace check for warp-macos (Linux / any runner).
# Works with Depot's Dagger sidecar (dagger already on PATH) or installs CLI locally.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.context/bin:${PATH}"
export DAGGER_NO_NAG="${DAGGER_NO_NAG:-1}"

if ! command -v dagger >/dev/null 2>&1; then
  echo "Dagger CLI not on PATH; installing to .context/bin..."
  "$ROOT/script/install_dagger_gha.sh"
  export PATH="${ROOT}/.context/bin:${PATH}"
fi

if [ -n "${DAGGER_CLOUD_TOKEN:-}" ]; then
  export DAGGER_ENGINE="${DAGGER_ENGINE:-cloud}"
fi

echo "== dagger =="
dagger version
echo "== dagger check (warp-macos) =="
dagger check