#!/usr/bin/env bash
# Install sccache when missing (macOS Homebrew or Linux download). No-op if present.
set -euo pipefail
if command -v sccache >/dev/null 2>&1; then
  sccache --version
  exit 0
fi
case "$(uname -s)" in
  Darwin)
    if command -v brew >/dev/null; then
      brew install sccache
    else
      echo "warning: brew missing; skipping sccache install" >&2
      exit 0
    fi
    ;;
  Linux)
    ARCH="$(uname -m)"
    case "$ARCH" in
      x86_64) TRIPLE=x86_64-unknown-linux-musl ;;
      aarch64) TRIPLE=aarch64-unknown-linux-musl ;;
      *)
        echo "warning: unsupported arch for sccache: $ARCH" >&2
        exit 0
        ;;
    esac
    VERSION="v0.10.0"
    URL="https://github.com/mozilla/sccache/releases/download/${VERSION}/sccache-${VERSION}-${TRIPLE}.tar.gz"
    TMP="$(mktemp -d)"
    curl -fsSL "$URL" | tar xz -C "$TMP"
    install -m755 "$TMP/sccache-${VERSION}-${TRIPLE}/sccache" "${HOME}/.local/bin/sccache" 2>/dev/null || {
      mkdir -p "${HOME}/.cargo/bin"
      install -m755 "$TMP/sccache-${VERSION}-${TRIPLE}/sccache" "${HOME}/.cargo/bin/sccache"
    }
    rm -rf "$TMP"
    ;;
esac
sccache --version