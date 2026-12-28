# Deploy

## Modal (`modal_app.py`)

Rust `warp-gateway` on port **8080** fronts the Mojo core on **8081** (same layout as the
old Python Strawberry gateway).

From the repo root, with [mojo-warp-server](https://github.com/SanhedrinTech/bristol-ventures/tree/main/main-projects/warp-agent/mojo-warp-server) checked out as `mojo-warp-server/` (or set `MOJO_BUILD_ROOT`):

```bash
modal deploy deploy/modal_app.py
```

## Gateway tests

```bash
./script/test_gateway
```

This runs the Rust parity suite (`gateway/src/gateway_tests.rs`), ported from Python
`test_gateway.py`.