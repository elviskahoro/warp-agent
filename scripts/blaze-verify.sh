#!/usr/bin/env bash
# Verification for bristol-ventures#138 (Blaze on elviskahoro/turso).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.blaze/bin:${HOME}/.cargo/bin:${PATH}"

if ! command -v blaze >/dev/null; then
  echo "blaze not found; install: curl -fsSL https://ix.dev/blaze | sh" >&2
  exit 1
fi

# shellcheck source=scripts/blaze-landlock-zig.sh
source "${ROOT}/scripts/blaze-landlock-zig.sh"
blaze_landlock_zig "${ROOT}"

echo "== blaze macro smoke (serde + strum) =="
cd "${ROOT}/testing/blaze-macro-smoke"
blaze check .
echo "OK: macro smoke"

echo "== blaze build tursopg =="
OUT="${ROOT}/target/release/tursopg" "${ROOT}/scripts/blaze-tursopg.sh"

echo "== blaze test turso_pg (postgres frontend) =="
cd "${ROOT}/postgres/frontend"
blaze test .
echo "OK: blaze verify"