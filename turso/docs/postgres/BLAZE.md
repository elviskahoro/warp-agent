# Building with [Blaze](https://ix.dev/blaze/)

Agents: the Conductor-vs-Blaze rules and fork workflow are summarized in the repo root
[`AGENTS.md`](../../AGENTS.md) (section *Fork, Conductor, Blaze, and DBOS*). This file is the longer
how-to for humans and for Blaze on capable hosts.

Blaze is an alternative Rust toolchain. In the **warp-agent** monorepo use `../../script/install_blaze`
(vendored under `vendors/blaze/`); elsewhere: `curl -fsSL https://ix.dev/blaze | sh`. It
builds this workspace without rustup and incrementally recompiles edited functions. On Linux it
needs user namespaces or Landlock for sandboxed build scripts; Conductor/Vercel microVMs often
lack that—use **RWX** (`.rwx/sandbox.yml`) or a normal Linux laptop/CI VM instead.

## Quick start (local)

```sh
curl -fsSL https://ix.dev/blaze | sh
export PATH="$HOME/.blaze/bin:$PATH"

# Typecheck the Postgres CLI crate
cd postgres/cli && blaze check

# Release binary at repo-root target/release/tursopg
./scripts/blaze-tursopg.sh
```

`cargo build -p tursopg --release` remains the default when Blaze is not installed.

On hosts without Landlock/user namespaces (including this Conductor microVM), `blaze build` stops
at sandboxed build scripts with `GapLandlock` or `MacroCrateWaitsForBuildScript` until you use
RWX or a full Linux environment.

### Blaze retry (2026-12-28, bristol-ventures#138)

With Blaze `0.20261222.2` on RWX (Ubuntu 26.04, Landlock available):

- **Proc-macros:** `serde_derive`, `strum_macros`, and `turso_pg_parser`'s `prost-derive` expand
  cleanly—the December 2026 macro panic is gone. Quick regression:
  `blaze check testing/blaze-macro-smoke`.
- **`branches`:** vendored `third_party/branches` forces the stable `abort` path; Blaze reports
  nightly but does not model `core::intrinsics::abort`.
- **Landlock + Zig:** `./scripts/blaze-landlock-zig.sh` copies Zig under `.context/tmp` so build
  scripts can read `lib/` (see `scripts/blaze-landlock-zig.sh`).
- **Full `tursopg`:** `blaze build` still ends with `is not checked in full` because many C
  `build.rs` scripts fail under the host supervisor (`UnsupportedNativeFlag`, `HostGuestFailed`
  for `aegis`, `aws-lc-sys`, `turso_pg_parser`, etc.). Use `cargo build -p tursopg --release` for
  a complete binary until Blaze handles this workspace's native deps.

Verify on RWX: `rwx run .rwx/blaze-verify.yml --wait` (macro smoke must pass; full build may still fail).

## RWX (recommended when Landlock is unavailable)

```sh
export RWX_ACCESS_TOKEN=…   # see team secret store
cd /path/to/turso
rwx sandbox push
rwx sandbox exec -- bash -lc '
  export PATH="$HOME/.blaze/bin:$HOME/.cargo/bin:$PATH"
  cd "$RWX_WORKSPACE"
  ./scripts/blaze-tursopg.sh
'
```

Push uses `.rwx/sandbox.yml`, which clones `https://github.com/elviskahoro/turso.git` at the
requested commit and installs Blaze on Ubuntu 26.04.

## Workspace notes

- Shared REPL code lives in the `turso_shell` crate (`cli/shell/`) so Blaze does not need
  `#[path]` includes between `tursodb` and `tursopg`.
- Large workspace: start checks/builds from `postgres/cli` rather than the repo root unless you
  intend to compile the whole tree.