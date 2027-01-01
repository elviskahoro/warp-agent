#!/usr/bin/env bash
# Source from CI build/test scripts (Depot / GHA). Idempotent.
export CI=true

# cargo-binstall resolves crates via the GitHub API; unauthenticated CI hits 403.
if [[ -n "${GITHUB_TOKEN:-}" && -z "${GH_TOKEN:-}" ]]; then
  export GH_TOKEN="$GITHUB_TOKEN"
fi
export CARGO_TERM_COLOR=always
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-1}"
export RUST_BACKTRACE="${RUST_BACKTRACE:-1}"

if [[ -z "${CARGO_BUILD_JOBS:-}" ]]; then
  if command -v sysctl >/dev/null 2>&1; then
    CARGO_BUILD_JOBS="$(sysctl -n hw.ncpu 2>/dev/null || echo 4)"
  else
    CARGO_BUILD_JOBS="$(nproc 2>/dev/null || echo 4)"
  fi
  export CARGO_BUILD_JOBS
fi

# Debug CI bundles (`script/bundle --debug`); thin dev profile already in Cargo.toml.
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-line-tables-only}"

if command -v sccache >/dev/null 2>&1; then
  export RUSTC_WRAPPER=sccache
  export SCCACHE_DIR="${SCCACHE_DIR:-$HOME/.cache/sccache}"
  export SCCACHE_ALLOW_INCREMENTAL="${SCCACHE_ALLOW_INCREMENTAL:-cache}"
  mkdir -p "$SCCACHE_DIR"
fi