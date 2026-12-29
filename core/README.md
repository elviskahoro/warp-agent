# warp-core (Rust)

Own backend for the Warp fork: `/api/v1/agent/*`, `harness-support/*`, and live terminal WebSocket `/sessions/join/<run_id>`. Direct port of [mojo-warp-server](https://github.com/SanhedrinTech/bristol-ventures/tree/main/main-projects/warp-agent/mojo-warp-server).

## Run

```bash
export WARP_SERVER_TOKEN=your-token
export WARP_DATA_DIR=/tmp/warp-runs   # optional persistence
export WARP_RWX_REPO=https://github.com/elviskahoro/warp-agent.git  # for real dispatch
export WARP_PUBLIC_URL=https://your-server.example

CORE_PORT=8081 WARP_WS_PORT=8082 cargo run -p warp-core
```

## Tests

```bash
cargo test -p warp-core
```

Parity with mojo `tests/test_router.mojo` is covered by `core/src/lib.rs` (`router_tests`) plus integration via `./script/smoke_rust_stack.sh`.