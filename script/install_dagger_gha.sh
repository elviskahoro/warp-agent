#!/usr/bin/env bash
# Install stable Dagger CLI into .context/bin (GitHub Actions or local).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

mkdir -p .context/bin
curl -fsSL https://dl.dagger.io/dagger/install.sh | BIN_DIR="$PWD/.context/bin" sh
export PATH="$PWD/.context/bin:$PATH"
dagger version