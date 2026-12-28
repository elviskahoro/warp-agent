# warp-gateway (Rust)

Public HTTP front for the embedded Warp agent stack: GraphQL `/graphql/v2` (async-graphql) plus REST proxy and side routes to **warp-core** (`CORE_URL` or legacy `MOJO_URL`, default `http://127.0.0.1:8081`).

Framework choice: see [../docs/rust-graphql-framework-choice.md](../docs/rust-graphql-framework-choice.md).

## SDL

Refresh from the Warp fork (same file the Python gateway uses):

```bash
cp ../warp/crates/warp_graphql_schema/api/schema.graphql schema/warp_schema.graphql
```

## Run (dev)

```bash
cargo run -p warp-gateway
```

Environment (parity with Python gateway):

- `PORT` — listen port (default `8080`)
- `WARP_SERVER_TOKEN` — bearer secret (`wk-` prefix accepted)
- `CORE_URL` — upstream REST core (`MOJO_URL` legacy alias)
- `WARP_WS_PORT` — session server for `/sessions/join/…` relay (default `8082`)

## Status

- SDL → dynamic schema at startup (`schema_build.rs`, `include_str!` on `schema/warp_schema.graphql`)
- Embedded GraphQL: `sdl_defaults.rs` fills every output type like Python `gen_schema.default`; `graphql_embedded.rs` adds real agent/cloud data; smoke tests execute **all** `RootQuery` and `RootMutation` fields (`script/smoke_graphql.sh`)
- Subscription: `warpDriveUpdates` (polls core runs)
- `/graphql/v2` HTTP + WS (auth middleware), `/api/v1/*` reverse proxy + `agent/run` repo injection
- Agent messages, harness pending-inputs, SSE `agent/events/stream`, session WS relay `/sessions/join/…`
- Parity tests: `./script/test_gateway` (port of Python `test_gateway.py`)
- Modal: [`deploy/modal_app.py`](../deploy/modal_app.py) (`warp-server` = core + gateway)