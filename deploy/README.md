# Deploy

## Modal (`modal_app.py`)

All Rust: `warp-server` runs **warp-core** (8081 + session WS 8082) and **warp-gateway** (8080).

```bash
modal deploy deploy/modal_app.py
```

## Gateway tests

```bash
./script/test_gateway
```

This runs the Rust parity suite (`gateway/src/gateway_tests.rs`), ported from Python
`test_gateway.py`.