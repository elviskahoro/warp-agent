#!/usr/bin/env bash
# Native Xcode build on the current Mac (used by GHA and local ./script/build_warp_macos.sh).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: macOS only." >&2
  exit 1
fi

export PATH="${HOME}/.cargo/bin:${PATH}"
FEATURES="${WARP_BUILD_FEATURES:-fast_dev}"
OUT="${WARP_MACOS_ARTIFACT:-$ROOT/.context/out/warp-oss-macos.tar.gz}"

cd "$ROOT/warp"
export WARP_EMBEDDED=1
export SERVER_ROOT_URL="${SERVER_ROOT_URL:-http://127.0.0.1:8080}"
export WS_SERVER_URL="${WS_SERVER_URL:-ws://127.0.0.1:8080/graphql/v2}"
./script/run --features "$FEATURES" --dont-open

APP="$(find target/debug/bundle/osx -maxdepth 1 -type d -name 'Warp*.app' 2>/dev/null | head -1)"
test -d "$APP"
mkdir -p "$(dirname "$OUT")"
tar -czf "$OUT" -C "$(dirname "$APP")" "$(basename "$APP")"
echo "artifact: $OUT"