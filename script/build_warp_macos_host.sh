#!/usr/bin/env bash
# Native Xcode build on macOS: Warp OSS .app + WarpOss.dmg (unsigned dev bundle).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ -f "$ROOT/script/ci_env.sh" ]]; then
  # shellcheck source=script/ci_env.sh
  source "$ROOT/script/ci_env.sh"
fi

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: macOS only." >&2
  exit 1
fi

export PATH="${HOME}/.cargo/bin:${PATH}"
FEATURES="${WARP_BUILD_FEATURES:-fast_dev,embedded_warp_stack}"
OUT_DMG="${WARP_MACOS_DMG_ARTIFACT:-$ROOT/.context/out/warp.dmg}"
OUT_TAR="${WARP_MACOS_ARTIFACT:-$ROOT/.context/out/warp-oss-macos.tar.gz}"

cd "$ROOT/warp"
export WARP_EMBEDDED=1
export SERVER_ROOT_URL="${SERVER_ROOT_URL:-http://127.0.0.1:8080}"
export WS_SERVER_URL="${WS_SERVER_URL:-ws://127.0.0.1:8080/graphql/v2}"
export WARP_SKIP_COMMON_SKILLS_INSTALL="${WARP_SKIP_COMMON_SKILLS_INSTALL:-1}"

if ! command -v create-dmg >/dev/null 2>&1; then
  echo "error: install create-dmg (e.g. brew install create-dmg)" >&2
  exit 1
fi

echo "Installing cargo-bundle..."
./script/install_cargo_bundle

echo "Installing cargo-about (third-party licenses in bundle)..."
./script/install_cargo_release_deps --no-build-deps

ARCH="$(uname -m)"
case "$ARCH" in
  arm64) BUNDLE_ARCH=aarch64 ;;
  x86_64) BUNDLE_ARCH=x86_64 ;;
  *) echo "error: unsupported mac arch: $ARCH" >&2; exit 1 ;;
esac

rustup target add "${BUNDLE_ARCH}-apple-darwin"

if [[ "${WARP_CI_MINIMAL_DMG:-}" == "1" ]]; then
  echo "Bundling Warp OSS (channel=oss, release-cli smoke, arch=$BUNDLE_ARCH, features=$FEATURES)..."
  ./script/bundle \
    --channel oss \
    --nosign \
    --nouniversal \
    --arch "$BUNDLE_ARCH" \
    --features "$FEATURES"
else
  echo "Bundling Warp OSS (channel=oss, debug, arch=$BUNDLE_ARCH, features=$FEATURES)..."
  ./script/bundle \
    --channel oss \
    --debug \
    --nosign \
    --nouniversal \
    --arch "$BUNDLE_ARCH" \
    --features "$FEATURES"
fi

if [[ "${WARP_CI_MINIMAL_DMG:-}" != "1" ]]; then
  DMG_SRC="$(find "$ROOT/warp/target" -name 'WarpOss.dmg' -type f 2>/dev/null | head -1)"
  test -n "$DMG_SRC" && test -f "$DMG_SRC"
fi

APP="$(find "$ROOT/warp/target" -path '*/bundle/osx/WarpOss.app' -type d 2>/dev/null | head -1)"
test -d "$APP"

mkdir -p "$(dirname "$OUT_DMG")" "$(dirname "$OUT_TAR")"

# Rebuild the dmg from the bundled app instead of shipping bundle's dmg
# as-is: on Depot runners the create-dmg/Finder copy produced images whose
# WarpOss.app/Contents/Resources was stripped to WarpOss.icns only (70 MB
# warp-server sidecar + settings_schema.json + bundled skills missing,
# while the tarball app was complete). Stage a clean copy, hdiutil-create,
# then mount-verify the sidecar made it in.
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/WarpOss.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname WarpOss -srcfolder "$STAGE" -fs APFS -format UDZO "$STAGE/WarpOss.dmg" >/dev/null
cp "$STAGE/WarpOss.dmg" "$OUT_DMG"
if [[ "${WARP_CI_MINIMAL_DMG:-}" == "1" ]]; then
  echo "CI minimal dmg: skipping warp-server sidecar mount verify"
elif [[ ",$FEATURES," == *",embedded_warp_stack,"* ]]; then
  VERIFY_MNT="$(mktemp -d)"
  hdiutil attach "$OUT_DMG" -nobrowse -mountpoint "$VERIFY_MNT" >/dev/null
  if [[ ! -f "$VERIFY_MNT/WarpOss.app/Contents/Resources/warp-server" ]]; then
    hdiutil detach "$VERIFY_MNT" >/dev/null 2>&1 || true
    echo "error: rebuilt dmg missing Contents/Resources/warp-server sidecar" >&2
    exit 1
  fi
  hdiutil detach "$VERIFY_MNT" >/dev/null
  rmdir "$VERIFY_MNT" 2>/dev/null || true
  echo "verified: dmg contains warp-server sidecar"
fi
tar -czf "$OUT_TAR" -C "$(dirname "$APP")" "$(basename "$APP")"
echo "dmg: $OUT_DMG"
echo "tarball: $OUT_TAR"