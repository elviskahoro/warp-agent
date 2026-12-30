# Rust GraphQL gateway: framework choice

Related tracking: [bristol-ventures#141](https://github.com/SanhedrinTech/bristol-ventures/issues/141). **Implementation lives in this repo** under `gateway/` (`warp-gateway`); there is no separate `mojo-warp-server` gateway deployment.

## Decision

| Layer | Choice |
| --- | --- |
| GraphQL execution | **async-graphql** (`dynamic-schema` for SDL-shaped defaults + override map) |
| HTTP / WebSocket routing | **Poem** via **async-graphql-poem** |
| SDL source | `warp/crates/warp_graphql_schema/api/schema.graphql` → `gateway/schema/warp_schema.graphql` |

## Options considered

### async-graphql vs Juniper

- **Juniper** + `juniper-from-schema` is the classic SDL → Rust path, but crates.io codegen is stale for modern Juniper, subscriptions in from-schema were historically unsupported, and a 5.5k-line schema implies huge generated surface or long compile times.
- **async-graphql** ships `graphql-transport-ws` (what the Warp client uses), supports runtime **dynamic-schema** (empty defaults on every field plus a small override map), and matches the fork’s existing cynic registration of the same SDL.

### Poem vs Axum (router only)

Both mount the same async-graphql engine. **Poem** is chosen for `#![forbid(unsafe_code)]` at the framework boundary and a single family of crates if we add OpenAPI or gRPC later (`poem-openapi`, `poem-grpc`). Axum would have been equivalent for proxy/SSE/session-relay work.

Note: **async-graphql** also forbids unsafe code in its own crate; the Poem choice is about the HTTP stack, not GraphQL internals.

## Implementation notes

- Refresh SDL: `gateway/scripts/sync-schema.sh` or copy from `warp/crates/warp_graphql_schema/api/schema.graphql` (see `gateway/README.md`).
- Dynamic schema and overrides are implemented in Rust: `schema_build.rs`, `overrides.rs` (`RootQuery.user`, `RootQuery.updatedCloudObjects`, `RootQuery.listAIConversations`, `RootSubscription.warpDriveUpdates`).
- Side routes in `api.rs`, `messages.rs`, `events.rs`, `sessions.rs`: Bearer / `Bearer wk-` auth, `environment_id` → repo on `agent/run`, request logging without token values, agent messages, SSE, session relay `/sessions/join/<run_id>` → `WARP_WS_PORT`.

## Core API

The REST run store and session WebSocket server live in **`core/`** (`warp-core`), ported from mojo-warp-server. Use `warp-server` or run `warp-core` + `warp-gateway` together.