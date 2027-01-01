#!/usr/bin/env bash
# CI entry: unsigned WarpOss.dmg on a macOS runner (Depot or GitHub-hosted).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck source=script/ci_env.sh
source "$ROOT/script/ci_env.sh"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: ci_build_warp_dmg.sh requires macOS." >&2
  exit 1
fi

ci_prep_disk_for_bundle() {
  echo "== disk before bundle =="
  df -h / /System/Volumes/Data 2>/dev/null || df -h
  # Prefer repo-local temp (Depot runners often fill /var/folders during cargo-bundle staging).
  export TMPDIR="${ROOT}/.context/ci-tmp"
  mkdir -p "$TMPDIR"
  if command -v brew >/dev/null 2>&1; then
    brew cleanup -s 2>/dev/null || true
  fi
  if [[ "${WARP_CI_MINIMAL_DMG:-}" == "1" ]]; then
    # Blaze preflight already ran; drop cached corpora to free GiB for duplicate .app copies.
    rm -rf \
      "${HOME}/.blaze/corpus" \
      "${HOME}/.blaze/sources" \
      "${HOME}/.blaze/store" \
      "${HOME}/.blaze/journal" \
      "${HOME}/.blaze/sdk-answers" \
      "${HOME}/.blaze/proc-macro" \
      "${HOME}/.blaze/build-script" \
      2>/dev/null || true
  fi
  echo "== disk after cleanup =="
  df -h / /System/Volumes/Data 2>/dev/null || df -h
}

ci_prep_disk_for_bundle

echo "== toolchain =="
uname -sm
xcode-select -p
xcodebuild -version | head -2

if ! command -v create-dmg >/dev/null 2>&1 || ! command -v protoc >/dev/null 2>&1; then
  echo "Installing Homebrew build deps (create-dmg, protobuf)..."
  brew install create-dmg protobuf
fi

export WARP_SKIP_COMMON_SKILLS_INSTALL="${WARP_SKIP_COMMON_SKILLS_INSTALL:-1}"
if [[ "${WARP_CI_MINIMAL_DMG:-}" == "1" ]]; then
  export WARP_BUILD_FEATURES="${WARP_BUILD_FEATURES:-fast_dev}"
  export WARP_SKIP_EMBEDDED_SERVER=1
  echo "CI minimal dmg: features=$WARP_BUILD_FEATURES (no embedded warp-server sidecar)"
fi
exec "$ROOT/script/build_warp_macos_host.sh"