# warp-agent

**Canonical repository:** [github.com/elviskahoro/warp-agent](https://github.com/elviskahoro/warp-agent)

Fully embedded Warp agent stack: three forks as git subtrees in
one repo, so the whole thing builds offline with path dependencies and
no external services except LLM API calls.

| Prefix | Fork | Source branch |
| --- | --- | --- |
| `warp/` | Warp fork | `elviskahoro/warp@master` |
| `turso/` | Turso fork (Postgres frontend `tursopg` passes the DBOS Rust probe) | `elviskahoro/turso@dbos-support` |
| `dbos-rust/` | DBOS Rust SDK fork | `elviskahoro/dbos-transact-rust@main` (fork of `dbos-inc/dbos-transact-rust`) |

Imported with `git subtree add --squash` (LFS smudge skipped; Windows
binaries under `warp/` stay LFS pointers).

Update a fork:

```bash
git fetch <remote> <branch>
git subtree pull --prefix=<dir> --squash <remote> <branch>
```

Remotes: `warpfork` = elviskahoro/warp, `tursofork` = elviskahoro/turso,
`dbosfork` = elviskahoro/dbos-transact-rust.

Vendor trees under `vendors/`:

- **`vendors/agent-frameworks/`** — coding-agent framework submodules (`goose`,
  `pi`, `Codewhale`, `jcode`, `openwarp`, `amazon-q-developer-cli`, `ante`,
  `thClaws`, `alphacode`, `octomind`, `aichat`, `gascity`, `adk-python`).
- **`vendors/agent-otel/`** — cross-harness telemetry and memory vendors (Beacon,
  `agent-top`, `traka`, `cetra`, and related Rust projects). See
  [`vendors/agent-otel/README.md`](vendors/agent-otel/README.md).
- **`vendors/blaze`** and **`vendors/warp-workflows`** — vendored trees, not
  submodules.

Fetch a submodule with
`git submodule update --init --depth 1 vendors/agent-frameworks/<name>` (or
`vendors/agent-otel/<name>`). Bump to latest default branch with
`git submodule update --remote`.

This repo is the **canonical** stack: fork subtrees, path-linked builds
(e.g. `warp/crates/agent-session` → `../turso/postgres/*`, `../dbos-rust`),
and the all-Rust server stack (`warp-core` + `warp-gateway`) — no Mojo runtime.

## Server stack (all Rust)

| Crate | Role |
| --- | --- |
| `core/` (`warp-core`) | Agent REST API + session WebSocket (replaces **mojo-warp-server**) |
| `gateway/` (`warp-gateway`) | Full Warp GraphQL SDL on `/graphql/v2` (embedded defaults + agent overrides), messages, SSE, REST proxy to core |
| `server/` (`warp-server`) | One process: core on 8081/8082 + gateway on `PORT` (8080) |

```bash
./script/run_embedded_stack.sh    # tursopg + DBOS + gateway + core (recommended)
cargo build --manifest-path server/Cargo.toml && cargo run --manifest-path server/Cargo.toml
# or separately:
cargo run -p warp-core            # PORT=8081, WARP_WS_PORT=8082
CORE_URL=http://127.0.0.1:8081 cargo run -p warp-gateway
./script/smoke_rust_stack.sh      # core + gateway + gateway unit tests
./script/check_rust_server.sh     # smoke + GraphQL full-surface tests + core/gateway unit tests
```

Embedded server layout and remaining gaps: [docs/rust-embedded-server.md](docs/rust-embedded-server.md).

GraphQL framework notes: [docs/rust-graphql-framework-choice.md](docs/rust-graphql-framework-choice.md).
`CORE_URL` (or legacy `MOJO_URL`) points the gateway at `warp-core`.

Blaze dev loop (Conductor → RWX when Landlock is missing): see [`AGENTS.md`](AGENTS.md).

DBOS on embedded tursopg: [`dbos-tursopg-integration/`](dbos-tursopg-integration/) (`cargo test` or `./script/check_dbos_turso_compat.sh e2e`).
