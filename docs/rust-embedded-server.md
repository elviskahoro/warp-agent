# All-Rust Warp server (embed)

## Layout

```
warp-server (one process, recommended)
├── embedded tursopg + DBOS (loopback pgwire, data under WARP_DATA_DIR)
├── warp-gateway :8080   GraphQL + messages + SSE + /api/v1 proxy
├── warp-core    :8081   Agent REST API (runs in postgres + DBOS checkpoints)
└── warp-core WS :8082   /sessions/join/<run_id> (session sharing)
```

Separate processes: `cargo run -p warp-core` and `CORE_URL=http://127.0.0.1:8081 cargo run -p warp-gateway`.

## Verify

```bash
./script/check_rust_server.sh        # smoke stack + embedded warp-server + GraphQL + unit tests
./script/run_embedded_stack.sh       # one process: tursopg + DBOS + gateway + core
./script/run_warp_embedded.sh        # Warp OSS client (fast_dev + WARP_EMBEDDED + token) against embedded server
./script/smoke_graphql.sh
cargo test -p warp-core --lib
cargo test -p warp-gateway
cargo build --manifest-path server/Cargo.toml   # full embedded binary
./script/check_dbos_turso_compat.sh e2e
```

## Environment

Same as the old mojo-warp-server + Strawberry gateway: `WARP_SERVER_TOKEN`, `WARP_DATA_DIR`, `WARP_RWX_*`, `WARP_PUBLIC_URL`, `WARP_WS_PORT`, `CORE_URL` (gateway → core). Set **`WARP_EMBEDDED=1`** and the same **`WARP_SERVER_TOKEN`** on the OSS client so it skips Firebase login but still enables Warp Drive, workflows, and agent mode against the local gateway.

## GraphQL (warp-gateway) — full embedded surface

Same SDL as production Warp (`gateway/schema/warp_schema.graphql`, ~5.5k lines): **every** `RootQuery`, `RootMutation`, and `RootSubscription` field is registered and executable on the embedded stack.

| Mechanism | Role |
| --- | --- |
| `sdl_defaults.rs` | Recursive default output values for all output types (parity with Python `gen_schema.default`) |
| `graphql_embedded.rs` | Root stubs + agent/cloud behavior where the client needs real shapes |
| `graphql_fixtures.rs` | Rich `user`, workspaces, billing, LLM picker, environments |
| `overrides.rs` | Core-backed runs, subscriptions, `task` / `taskSecrets` / `executionConfig`, `createAgentTask` |

**Real data (not only defaults):** `user`, `updatedCloudObjects`, `getCloudEnvironments`, `listAIConversations`, `cloudObject`, `task`, `taskSecrets`, `Task.executionConfig`, `createAgentTask` (→ core REST), `updateAgentTask`, `issueTaskIdentityToken`, `prewarmedSandboxConfig`, subscription `warpDriveUpdates`.

**Client endpoint:** `POST https://<host>:8080/graphql/v2?op=<OperationName>` with `Authorization: Bearer <WARP_SERVER_TOKEN>` (or `wk-…` prefix).

**Optional env for sandbox agents:** `WARP_LLM_GATEWAY_URL`, `WARP_LLM_GATEWAY_KEY`, `WARP_LLM_MODEL_ID` (`taskSecrets.gateway`).

Smoke tests (`gateway/src/graphql_smoke.rs`) run all root queries, all root mutations (SDL-minimal variables), and client-shaped documents in `graphql_queries.rs`.

## Embedded data layer

- **Agent runs** persist in `warp_agent_runs` (tursopg via sqlx); terminal states fire a DBOS `warp_run_checkpoint` workflow.
- **Warp-only `warp-core`** (without `warp-server`) still uses file-backed `WARP_DATA_DIR` unless `WARP_DATABASE_URL` is set.
- **Warp Drive** persists in `WARP_DATA_DIR/drive_objects.json` on the gateway: workflows, folders, notebooks, and generic-string objects (including **env-var collections** as `JsonEnvVarCollection`). Create/update mutations for those types are wired; `updatedCloudObjects` merges the store with built-in cloud-environment fixtures.

## Not yet (outside GraphQL surface)

- Trash/delete/move, workflow enums, MCP gallery objects, and other Drive mutations not yet mapped to the local store
- Production Warp Cloud business logic for mutations that still return SDL defaults
- Dagger + DBOS local dispatch on by default; set `WARP_DISPATCH_MODE=rwx` for cloud (`docs/agent-dispatch.md`)