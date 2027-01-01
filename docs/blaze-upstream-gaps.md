# Blaze upstream gaps (warp-agent)

Warp uses [Blaze](https://ix.dev/blaze) for fast incremental **check** on Depot/Linux/macOS.
The macOS **WarpOss.dmg** still uses `cargo bundle` until these upstream limits move.

Trackers referenced in-repo: [indexable-inc/blaze#5373](https://github.com/indexable-inc/blaze/issues/5373) (git deps),
[#5746](https://github.com/indexable-inc/blaze/issues/5746) (patches). Internal notes: SanhedrinTech/ai #374–#376 (build scripts, cynic).

## Repro commands (from repo root)

```bash
./script/install_blaze
./script/blaze_warp_incremental.sh          # Linux or macOS — partial expected
./script/ci_blaze_depot.sh                # Linux + Landlock (Depot)
./script/ci_blaze_macos.sh                # macOS Depot
```

| Gap | Symptom | Minimal repro | Warp mitigation |
|-----|---------|---------------|-----------------|
| Git `git =` deps | `GitDependency` | Any `git` dep in `warp/Cargo.toml` | Vendored path deps (`vendors/BLAZE-VENDORED.md`) |
| `[patch]` tables | `UnsupportedPatch*` | `[patch.crates-io]` in workspace | Vendored path deps |
| `aws-lc-sys` build script | `UnsupportedNativeFlag`, missing `EVP_*` | `./script/blaze check crates/warp_core` | Partial check (~95% bodies); cargo on mac for dmg |
| `ring` / `cc-rs` on Linux | build script refused / macro waits | `./script/blaze-gateway check gateway` | Partial; Depot still runs gateway `cargo test` |
| Cynic derives | `could not compile graphql` | `./script/blaze check crates/graphql` | Informational probe only in CI |
| Metal `OUT_DIR` shaders | `include_bytes` / missing uniforms | `./script/blaze check crates/warpui` | Partial (~99% on macOS); cargo bundle |
| No `--features` | cannot select `fast_dev,embedded_warp_stack` | `./script/blaze build app --bin warp-oss` | mac dmg uses cargo `script/bundle` |
| JIT vs release binary | blaze default build not codesign-ready | `blaze build` docs | `--aot-experimental` TBD for CI |

## Upstream issues filed (warp-agent CI)

| Topic | Issue |
|-------|--------|
| aws-lc-sys / rustls | https://github.com/indexable-inc/blaze/issues/6087 |
| Build scripts + cc-rs / async-graphql | https://github.com/indexable-inc/blaze/issues/6088 |
| Cynic derives | https://github.com/indexable-inc/blaze/issues/6089 |
| `OUT_DIR` / Metal `include_bytes!` | https://github.com/indexable-inc/blaze/issues/6090 |
| Cargo `--features` | https://github.com/indexable-inc/blaze/issues/6091 |

Existing: git deps [#5373](https://github.com/indexable-inc/blaze/issues/5373), patches [#5746](https://github.com/indexable-inc/blaze/issues/5746).

## Depot layout (this repo)

| Workflow | Blaze role |
|----------|------------|
| `warp-dagger-depot` | `blaze-typecheck` (Linux), `blaze-typecheck-macos`; optional skip dmg via `build_dmg=false` |
| `blaze-depot` | Standalone Linux smoke |
| `warp-rust-tests` | `blaze-gateway-tests` parallel to `cargo test` |

Corpus cache key: `runner.os` + `vendors/blaze/VERSION` + `warp/Cargo.lock`.