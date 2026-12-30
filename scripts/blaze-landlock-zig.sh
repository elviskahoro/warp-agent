#!/usr/bin/env bash
# Blaze sandboxes build scripts with zig cc under Landlock. On Linux the worker
# often cannot read Zig's library tree under $HOME/.blaze/zig, which makes every
# C-dependency build script fail with "unable to open zig lib directory". Copy Zig
# into the workspace (already readable) and replace the versioned install with a
# symlink. Safe to call repeatedly; no-op when the symlink is already in place.
set -euo pipefail

blaze_landlock_zig() {
  local root="${1:?workspace root}"
  local zig_slot="${HOME}/.blaze/zig/0.17.1"
  local ws_zig="${root}/.context/tmp/blaze-zig-0.17.1"

  if [[ -L "${zig_slot}" && -d "${ws_zig}/lib" ]]; then
    return 0
  fi

  if [[ ! -x "${zig_slot}/zig" ]]; then
    # Trigger a Blaze fetch of the Zig toolchain (first check may fail).
    blaze check "${root}/core" >/dev/null 2>&1 || true
  fi

  if [[ ! -d "${zig_slot}/lib" ]]; then
    echo "blaze-landlock-zig: Zig tree missing at ${zig_slot}" >&2
    return 1
  fi

  mkdir -p "$(dirname "${ws_zig}")"
  rm -rf "${ws_zig}"
  cp -a "${zig_slot}/." "${ws_zig}/"
  rm -rf "${zig_slot}"
  ln -s "${ws_zig}" "${zig_slot}"
}

if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
  blaze_landlock_zig "$(cd "$(dirname "$0")/.." && pwd)"
fi