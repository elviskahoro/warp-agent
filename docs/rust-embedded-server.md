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
./script/smoke_rust_stack.sh
cargo test -p warp-core
cargo test -p warp-gateway
./script/check_dbos_turso_compat.sh e2e   # DB layer proof (not yet wired into core runs)
```

## Environment

Same as the old mojo-warp-server + Strawberry gateway: `WARP_SERVER_TOKEN`, `WARP_DATA_DIR`, `WARP_RWX_*`, `WARP_PUBLIC_URL`, `WARP_WS_PORT`, `CORE_URL` (gateway → core).

## GraphQL (warp-gateway)

Root overrides (real data, not SDL stubs): `user`, `updatedCloudObjects`, `listAIConversations`, `getCloudEnvironments`, subscription `warpDriveUpdates`.

Embedded `user` includes workspaces, billing, credits, harnesses, and full LLM picker shapes for client startup queries (`graphql_queries.rs` tests the full `GetUser` document).

List-valued override fields use proper object parents (see `schema_build::as_field_value`).

## Not yet

- DBOS-durable run workflows (runs are file-backed like Mojo slice 1)
- Remaining RootQuery/Mutation fields (default stub resolvers)