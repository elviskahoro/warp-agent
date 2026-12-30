#!/usr/bin/env bash
# Build tursopg with Blaze. Requires: curl -fsSL https://ix.dev/blaze | sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${OUT:-$ROOT/target/release/tursopg}"
export PATH="${HOME}/.blaze/bin:${HOME}/.cargo/bin:${PATH}"

# shellcheck source=scripts/blaze-landlock-zig.sh
source "${ROOT}/scripts/blaze-landlock-zig.sh"
blaze_landlock_zig "${ROOT}"

if ! command -v blaze >/dev/null; then
  echo "blaze not found; install: curl -fsSL https://ix.dev/blaze | sh" >&2
  exit 1
fi

mkdir -p "$(dirname "$OUT")"
cd "$ROOT/postgres/cli"
echo "blaze build tursopg -> $OUT"
blaze build . --bin tursopg -o "$OUT"
test -x "$OUT"
echo "OK: $OUT"