# Rust GraphQL gateway: framework choice

Tracks [bristol-ventures#141](https://github.com/SanhedrinTech/bristol-ventures/issues/141).

## Decision

| Layer | Choice |
| --- | --- |
| GraphQL execution | **async-graphql** (`dynamic-schema` for SDL-shaped defaults + override map) |
| HTTP / WebSocket routing | **Poem** via **async-graphql-poem** |
| SDL source | `warp/crates/warp_graphql_schema/api/schema.graphql` (same as Python `gateway/warp_schema.graphql`) |

Strawberry + Starlette in `mojo-warp-server/gateway/` remains the behavior reference until `test_gateway.py` passes against the Rust binary.

## Options considered

### async-graphql vs Juniper

- **Juniper** + `juniper-from-schema` is the classic SDL → Rust path, but crates.io codegen is stale for modern Juniper, subscriptions in from-schema were historically unsupported, and a 5.5k-line schema implies huge generated surface or long compile times.
- **async-graphql** ships `graphql-transport-ws` (what the Warp client uses), supports runtime **dynamic-schema** (closest analog to `gen_schema.py` empty defaults + `overrides.py`), and matches the fork’s existing cynic registration of the same SDL.

### Poem vs Axum (router only)

Both mount the same async-graphql engine. **Poem** is chosen for `#![forbid(unsafe_code)]` at the framework boundary and a single family of crates if we add OpenAPI or gRPC later (`poem-openapi`, `poem-grpc`). Axum would have been equivalent for proxy/SSE/session-relay work.

Note: **async-graphql** also forbids unsafe code in its own crate; the Poem choice is about the HTTP stack, not GraphQL internals.

## Implementation notes

- Refresh SDL: copy or symlink from `warp/crates/warp_graphql_schema/api/schema.graphql` into `gateway/schema/warp_schema.graphql` (one command, documented in `gateway/README.md`).
- Codegen: port `gateway/gen_schema.py` to a Rust build step or `xtask` that registers dynamic types and default resolvers; override keys mirror `overrides.py` (`RootQuery.user`, `RootQuery.updatedCloudObjects`, `RootQuery.listAIConversations`, `RootSubscription.warpDriveUpdates`).
- Preserve gateway quirks from `docs/own-backend-api-surface.md` in the monorepo: Bearer / `Bearer wk-` auth, `environment_id` → repo on `agent/run`, request logging without token values, session relay `/sessions/join/<run_id>`.

## Out of scope here

- Replacing the Mojo core (REST run store, session server on :8082) — separate work.
- Removing Python from the server image — cut over when parity and tests are green.