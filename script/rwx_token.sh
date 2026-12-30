#!/usr/bin/env bash
# Map Conductor-injected RWX PAT to the env var the `rwx` CLI reads.
#
# In elviskahoro Conductor cloud workspaces, the org token is injected as
# RWX_ACCESS_TOKEN_ELVISKAHORO — not RWX_ACCESS_TOKEN. Source before any rwx call:
#   source "$(git rev-parse --show-toplevel)/script/rwx_token.sh"
#
# Exits 1 if neither variable is set (when sourced, use: source ... || exit 1).

if [[ -n "${RWX_ACCESS_TOKEN:-}" ]]; then
  : # already configured (local laptop or explicit export)
elif [[ -n "${RWX_ACCESS_TOKEN_ELVISKAHORO:-}" ]]; then
  export RWX_ACCESS_TOKEN="$RWX_ACCESS_TOKEN_ELVISKAHORO"
else
  echo "RWX: set RWX_ACCESS_TOKEN, or use Conductor cloud env RWX_ACCESS_TOKEN_ELVISKAHORO" >&2
  return 1 2>/dev/null || exit 1
fi