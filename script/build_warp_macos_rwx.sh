#!/usr/bin/env bash
echo "error: macOS Warp builds use Dagger on GHA macos-15 or a local Mac." >&2
echo "       ./script/build_warp_macos.sh" >&2
echo "       docs/dagger-macos-build.md" >&2
exit 1