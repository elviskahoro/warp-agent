#!/usr/bin/env bash
# Fast local Blaze sweep for incremental Warp work (from repo root).
#
# Mirrors the expectations in .depot/workflows/blaze-depot.yml plus warp_core
# (partial ok on upstream aws-lc-sys limits). NOT the build of record — Depot
# CI remains authoritative (see AGENTS.md).
#
# Usage:
#   ./script/blaze_warp_incremental.sh
#   ./script/blaze_warp_incremental.sh crates/settings   # extra crate(s)

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ -z "${BLAZE_SKIP_SETUP:-}" ]]; then
  python3 script/test_blaze_setup.py
fi

partial_ok() {
  local label=$1
  shift
  set +e
  local OUT CODE
  OUT="$("$@" 2>&1)"
  CODE=$?
  echo "$OUT" | tail -n 12
  if [ "$CODE" -eq 0 ]; then
    echo "${label}: blaze check OK (full)"
    return 0
  fi
  if echo "$OUT" | grep -qE 'GitDependency|UnsupportedPatch'; then
    echo "${label}: FAILED graph refusal (vendoring regression — fix vendors/)" >&2
    return 1
  fi
  if echo "$OUT" | grep -qE 'is not checked in full|could not compile'; then
    local bodies
    bodies="$(echo "$OUT" | grep -Eo '[0-9]+ of [0-9]+ bodies were checked in full' | tail -1 || true)"
    echo "${label}: PARTIAL blaze check${bodies:+ ($bodies)}"
    return 0
  fi
  echo "${label}: blaze check FAILED (exit $CODE)" >&2
  return "$CODE"
}

echo "== blaze leaf crate (full) =="
./script/blaze check crates/fuzzy_match

echo "== blaze warp_core (partial ok) =="
partial_ok warp_core ./script/blaze check crates/warp_core

echo "== blaze gateway (partial ok) =="
partial_ok gateway ./script/blaze-gateway check gateway

echo "== blaze managed_secrets (partial ok) =="
partial_ok managed_secrets ./script/blaze check crates/managed_secrets

echo "== blaze warp_terminal (partial ok) =="
partial_ok warp_terminal ./script/blaze check crates/warp_terminal

echo "== blaze warpui (partial ok) =="
partial_ok warpui ./script/blaze check crates/warpui

for extra in "$@"; do
  echo "== blaze ${extra} (caller-requested) =="
  partial_ok "${extra}" ./script/blaze check "${extra}"
done

echo "OK: blaze incremental sweep finished"