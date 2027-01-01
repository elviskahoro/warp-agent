# Maintainer guide

Technical layout and commands for working on **warp-agent**. The
[root README](../README.md) is vision-only; this doc is for people hacking on
the monorepo.

**Canonical repository:** [github.com/elviskahoro/warp-agent](https://github.com/elviskahoro/warp-agent)

## Monorepo layout

Fully embedded Warp agent stack: three forks as git subtrees in one repo, so the
whole thing builds offline with path dependencies and no external services except
LLM API calls.

| Prefix | Fork | Source branch |
| --- | --- | --- |
| `warp/` | Warp fork | `elviskahoro/warp@master` |
| `turso/` | Turso fork (Postgres frontend `tursopg` passes the DBOS Rust probe) | `elviskahoro/turso@dbos-support` |
| `dbos-rust/` | DBOS Rust SDK fork | `elviskahoro/dbos-transact-rust@main` (fork of `dbos-inc/dbos-transact-rust`) |

Imported with `git subtree add --squash` (LFS smudge skipped; Windows binaries
under `warp/` stay LFS pointers).

Update a fork:

```bash
git fetch <remote> <branch>
git subtree pull --prefix=<dir> --squash <remote> <branch>
```

Remotes: `warpfork` = elviskahoro/warp, `tursofork` = elviskahoro/turso,
`dbosfork` = elviskahoro/dbos-transact-rust.

Path-linked builds (e.g. `warp/crates/agent-session` → `../turso/postgres/*`,
`../dbos-rust`) and the all-Rust server stack (`warp-core` + `warp-gateway`) —
no Mojo runtime.

## Vendor trees

Under `vendors/`:

- **`vendors/agent-frameworks/`** — coding-agent framework submodules. See
  [`vendors/agent-frameworks/README.md`](../vendors/agent-frameworks/README.md)
  and [`LICENSES.md`](../vendors/agent-frameworks/LICENSES.md).
- **`vendors/agent-otel/`** — cross-harness telemetry and memory vendors. See
  [`vendors/agent-otel/README.md`](../vendors/agent-otel/README.md).
- **`vendors/blaze`** and **`vendors/warp-workflows`** — vendored trees, not
  submodules.

```bash
git submodule update --init --depth 1 vendors/agent-frameworks/<name>
git submodule update --init --depth 1 vendors/agent-otel/<name>
git submodule update --remote vendors/agent-frameworks   # bump to latest default branch
```

## Server stack (all Rust)

| Crate | Role |
| --- | --- |
| `core/` (`warp-core`) | Agent REST API + session WebSocket |
| `gateway/` (`warp-gateway`) | Warp GraphQL SDL on `/graphql/v2`, messages, SSE, REST proxy to core |
| `server/` (`warp-server`) | One process: core on 8081/8082 + gateway on `PORT` (8080) |

```bash
./script/run_embedded_stack.sh    # tursopg + DBOS + gateway + core (recommended)
cargo build --manifest-path server/Cargo.toml && cargo run --manifest-path server/Cargo.toml
cargo run -p warp-core            # PORT=8081, WARP_WS_PORT=8082
CORE_URL=http://127.0.0.1:8081 cargo run -p warp-gateway
./script/smoke_rust_stack.sh
./script/check_rust_server.sh
```

Further reading:

- [rust-embedded-server.md](rust-embedded-server.md) — layout and gaps
- [rust-graphql-framework-choice.md](rust-graphql-framework-choice.md)
- [dbos-turso-embedded.md](dbos-turso-embedded.md)
- [`dbos-tursopg-integration/`](../dbos-tursopg-integration/) — `./script/check_dbos_turso_compat.sh e2e`
- [dagger-macos-build.md](dagger-macos-build.md) · [dagger-quickstart.md](dagger-quickstart.md)
- [AGENTS.md](../AGENTS.md) — Blaze / Conductor / RWX dev loop
- `./script/check_agent_framework_licenses.sh` (after submodule init)

`CORE_URL` (or legacy `MOJO_URL`) points the gateway at `warp-core`.

## DBOS fork ↔ upstream (Conductor + RWX)

Fork on GitHub: [elviskahoro/dbos-transact-rust](https://github.com/elviskahoro/dbos-transact-rust).
Subtree in this repo: `dbos-rust/`.

**Warp OSS `cargo bundle`:** `warp-agent-engine` path-depends on `dbos-rust/crates/dbos`.
When Cargo resolves that from `warp/`, it inherits `[workspace.package]` from `warp/Cargo.toml`,
not `dbos-rust/`. Keep **explicit** `[package]` metadata in `dbos-rust/crates/dbos` and
`dbos-macros` (no `edition.workspace = true`, etc.) and a **path** `dbos-macros` dep — re-apply
after upstream subtree merges. Verify: `cd warp && cargo metadata --format-version 1 >/dev/null`.

Open a Conductor workspace on the fork to merge
[dbos-inc/dbos-transact-rust](https://github.com/dbos-inc/dbos-transact-rust) `main`:

```bash
source "$(git rev-parse --show-toplevel)/script/rwx_token.sh"  # Conductor: RWX_ACCESS_TOKEN_ELVISKAHORO → RWX_ACCESS_TOKEN
rwx run .rwx/dbos-upstream-sync.yml --wait              # dry-run
rwx run .rwx/dbos-upstream-sync.yml --init run=1 --wait # creates workspace
```

Requires RWX secret `CONDUCTOR_API_KEY` (same as
[oss-hq dispatch-issues](https://github.com/elviskahoro/oss-hq/blob/main/.rwx/dispatch-issues.yml)).
Dagger entrypoint: `ci/main.py dbos-upstream-sync` (see [`ci/README.md`](../ci/README.md)).
Prompt: [`prompts/dbos-upstream-sync.md`](../prompts/dbos-upstream-sync.md).