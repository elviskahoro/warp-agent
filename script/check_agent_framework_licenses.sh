#!/usr/bin/env bash
# Verifies each vendors/agent-frameworks/* submodule has a recognized root license.
set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
FRAMEWORKS_DIR="$REPO_ROOT/vendors/agent-frameworks"

FRAMEWORKS=(
  Codewhale adk-python aichat alphacode amazon-q-developer-cli ante gascity goose
  jcode octomind openwarp pi thClaws
  amber gritql ripgrep xerj infigraph difftastic graphify ck
)

LICENSE_CANDIDATES=(
  LICENSE LICENSE.md LICENSE.txt
  LICENSE-MIT LICENSE.MIT
  LICENSE-APACHE LICENSE.APACHE
  LICENSE-AGPL
)

classify_license() {
  python3 - "$1" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text(errors="replace")[:12000]
if "GNU AFFERO GENERAL PUBLIC LICENSE" in text:
    print("AGPL-3.0")
elif "Apache License" in text and "Version 2.0" in text:
    print("Apache-2.0")
elif "MIT License" in text or "The MIT License (MIT)" in text:
    print("MIT")
elif "Permission is hereby granted" in text:
    print("MIT")
elif any(
    x in text
    for x in (
        "Business Source License",
        "Server Side Public License",
        "Elastic License",
    )
):
    print("RESTRICTED")
else:
    print("unknown")
PY
}

allow_license() {
  case "$1" in
    MIT | Apache-2.0 | AGPL-3.0) return 0 ;;
    *) return 1 ;;
  esac
}

fail=0

for name in "${FRAMEWORKS[@]}"; do
  dir="$FRAMEWORKS_DIR/$name"
  if [[ ! -d "$dir" ]] || [[ -z "$(ls -A "$dir" 2>/dev/null)" ]]; then
    echo "SKIP $name (submodule not initialized — run: git submodule update --init --depth 1 vendors/agent-frameworks/$name)"
    continue
  fi

  found=0
  licenses=()
  has_ok=0
  for cand in "${LICENSE_CANDIDATES[@]}"; do
    path="$dir/$cand"
    if [[ -f "$path" ]]; then
      found=1
      spdx="$(classify_license "$path")"
      licenses+=("$cand:$spdx")
      if [[ "$spdx" == "RESTRICTED" ]]; then
        echo "FAIL $name — non-redistributable root license in $cand ($spdx)"
        fail=1
      elif allow_license "$spdx"; then
        has_ok=1
      fi
    fi
  done

  if [[ "$found" -eq 0 ]]; then
    echo "FAIL $name — no root LICENSE file (expected one of: ${LICENSE_CANDIDATES[*]})"
    fail=1
    continue
  fi

  if [[ "$has_ok" -eq 0 ]]; then
    echo "FAIL $name — no recognized permissive root license"
    fail=1
  fi

  joined=$(IFS=,; echo "${licenses[*]}")
  echo "OK   $name — $joined"
done

if [[ "$fail" -ne 0 ]]; then
  echo "Agent framework license check failed."
  exit 1
fi

echo "Agent framework license check passed."