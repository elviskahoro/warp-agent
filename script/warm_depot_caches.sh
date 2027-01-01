#!/usr/bin/env bash
# Dispatch all Blaze-forward Depot workflows on a ref to warm branch caches.
# Usage: ./script/warm_depot_caches.sh [ref]
set -euo pipefail
REF="${1:-main}"
REPO="${WARP_DEPOT_REPO:-elviskahoro/warp-agent}"
for wf in warp-ci-fast.yml warp-dagger-depot.yml blaze-depot.yml warp-rust-tests.yml; do
  echo "== dispatch $wf @ $REF =="
  depot ci dispatch --repo "$REPO" --workflow "$wf" --ref "$REF"
done
echo "OK: warming dispatches queued (watch with depot ci workflow list --repo $REPO)"