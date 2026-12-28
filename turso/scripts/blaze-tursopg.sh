#!/usr/bin/env bash
# Build tursopg with Blaze. Requires: curl -fsSL https://ix.dev/blaze | sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${OUT:-$ROOT/target/release/tursopg}"
# Prefer monorepo vendored blaze when run from warp-agent/turso/.
if [[ -f "$ROOT/../script/install_blaze" ]]; then
  # shellcheck source=/dev/null
  source "$ROOT/../script/install_blaze"
elif [[ -f "$ROOT/script/install_blaze" ]]; then
  # shellcheck source=/dev/null
  source "$ROOT/script/install_blaze"
else
  export PATH="${HOME}/.blaze/bin:${PATH}"
  if ! command -v blaze >/dev/null; then
    echo "blaze not found; run warp-agent/script/install_blaze or curl -fsSL https://ix.dev/blaze | sh" >&2
    exit 1
  fi
fi

mkdir -p "$(dirname "$OUT")"
cd "$ROOT/postgres/cli"
echo "blaze build tursopg -> $OUT"
if blaze build . --bin tursopg -o "$OUT"; then
  test -x "$OUT"
  echo "OK (blaze): $OUT"
  exit 0
fi

echo "blaze could not complete (pg_query C API / build scripts); using cargo" >&2
export PATH="${HOME}/.cargo/bin:${PATH}"
cargo build -p tursopg --release
BUILT="$ROOT/target/release/tursopg"
if [[ "$BUILT" != "$OUT" ]]; then
  install -m755 "$BUILT" "$OUT"
fi
test -x "$OUT"
echo "OK (cargo): $OUT"