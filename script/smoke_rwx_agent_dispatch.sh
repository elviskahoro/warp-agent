#!/usr/bin/env bash
# Run the shared Dagger dispatch path inside an RWX sandbox (same binary as cloud dispatch).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"

if [ -z "${RWX_ACCESS_TOKEN:-}" ] && [ -n "${RWX_ACCESS_TOKEN_ELVISKAHORO:-}" ]; then
  export RWX_ACCESS_TOKEN="$RWX_ACCESS_TOKEN_ELVISKAHORO"
fi
if [ -z "${RWX_ACCESS_TOKEN:-}" ]; then
  echo "Set RWX_ACCESS_TOKEN (or RWX_ACCESS_TOKEN_ELVISKAHORO)" >&2
  exit 1
fi

command -v rwx >/dev/null || { echo "rwx CLI not found" >&2; exit 1; }

RUN_ID="rwx-smoke-$(date +%s)"

rwx lint "$ROOT/.rwx/agent-run.yml"

# Do not pass commit-sha: RWX uploads a git patch for unpushed local changes.
echo "Starting RWX agent-dispatch smoke (run-id=$RUN_ID)..."
rwx run "$ROOT/.rwx/agent-run.yml" \
  --target agent-dispatch \
  --wait \
  --fail-fast \
  --title "warp-agent-dispatch smoke" \
  --init "run-id=$RUN_ID" \
  --init "prompt=embedded rwx dagger smoke" \
  --init "flow=dagger"

echo "smoke_rwx_agent_dispatch: ok"