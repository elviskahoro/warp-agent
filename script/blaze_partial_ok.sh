# shellcheck shell=bash
# Shared helpers for Blaze CI/local sweeps. Source from blaze_warp_incremental.sh / ci_blaze_*.sh .

blaze_partial_ok() {
  local label=$1
  shift
  set +e
  local OUT CODE
  OUT="$("$@" 2>&1)"
  CODE=$?
  echo "$OUT" | tail -n 12
  if [ "$CODE" -eq 0 ]; then
    echo "${label}: blaze check OK (full)"
    return 0
  fi
  if echo "$OUT" | grep -qE 'GitDependency|UnsupportedPatch'; then
    echo "${label}: FAILED graph refusal (vendoring regression — fix vendors/)" >&2
    return 1
  fi
  if echo "$OUT" | grep -qE 'is not checked in full|could not compile'; then
    local bodies
    bodies="$(echo "$OUT" | grep -Eo '[0-9]+ of [0-9]+ bodies were checked in full' | tail -1 || true)"
    echo "${label}: PARTIAL blaze check${bodies:+ ($bodies)}"
    return 0
  fi
  echo "${label}: blaze check FAILED (exit $CODE)" >&2
  return "$CODE"
}

blaze_info_probe() {
  local label=$1
  shift
  set +e
  local OUT CODE
  OUT="$("$@" 2>&1)"
  CODE=$?
  echo "$OUT" | tail -n 20
  echo "${label}: exit=$CODE (informational)"
  return 0
}