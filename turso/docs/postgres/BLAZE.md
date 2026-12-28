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