# All-Rust Warp server (embed)

## Layout

```
warp-server (one process, recommended)
├── warp-gateway :8080   GraphQL + messages + SSE + /api/v1 proxy
├── warp-core    :8081   Agent REST API
└── warp-core WS :8082   /sessions/join/<run_id> (session sharing)
```

Separate processes: `cargo run -p warp-core` and `CORE_URL=http://127.0.0.1:8081 cargo run -p warp-gateway`.

## Verify

```bash
./script/check_rust_server.sh   # smoke stack + full GraphQL surface tests + unit tests
./script/smoke_graphql.sh       # all RootQuery / RootMutation fields execute without errors
cargo test -p warp-core
cargo test -p warp-gateway
./script/check_dbos_turso_compat.sh e2e   # DB layer proof (not yet wired into core runs)
```

## Environment

Same as the old mojo-warp-server + Strawberry gateway: `WARP_SERVER_TOKEN`, `WARP_DATA_DIR`, `WARP_RWX_*`, `WARP_PUBLIC_URL`, `WARP_WS_PORT`, `CORE_URL` (gateway → core).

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

## Not yet (outside GraphQL surface)

- DBOS-durable run workflows (runs are file-backed like Mojo slice 1)
- Production Warp Cloud business logic inside individual mutations (embedded responses are structurally valid defaults + fixtures, not durable Warp Drive / billing state)