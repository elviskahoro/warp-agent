# CI/CD speed (Depot)

## Which workflow when

| Goal | Command | Typical wall time (warm) |
|------|---------|--------------------------|
| **Fastest** — Rust graph only | `depot ci dispatch --repo elviskahoro/warp-agent --workflow warp-ci-fast.yml --ref <branch>` | ~5–15m Linux |
| **Default** — Linux + macOS Blaze | `depot ci dispatch --workflow warp-dagger-depot.yml --ref <branch>` (defaults: no dmg, no dagger) | ~10–20m |
| **Server tests** | `depot ci dispatch --workflow warp-rust-tests.yml --ref <branch>` | Blaze ∥ cargo |
| **Release dmg** | `… --input build_dmg=true --input run_dagger=true` | Full embedded stack |
| **Faster dmg smoke** | `… --input build_dmg=true --input minimal_dmg=true` | Skips warp-server sidecar build |
| **Warm all caches** | `./script/warm_depot_caches.sh main` | Queues 4 workflows |

Always **dispatch** (or push) on the branch — never rely on inline `depot ci run` for cache (`AGENTS.md`).

Register new workflows with Depot after adding `.github/workflows/*.yml`:

```bash
depot ci migrate workflows -y
```

## What we optimized

- **Blaze corpus cache** on Linux and macOS (`~/.blaze/{corpus,store,…}`).
- **Single macOS runner** when building dmg: full `ci_blaze_macos` only on blaze-only runs; dmg job runs **`ci_blaze_macos_preflight`** then cargo.
- **Optional jobs** via `build_dmg` / `run_dagger` (default **off**).
- **`script/ci_env.sh`**: `CARGO_BUILD_JOBS`, incremental, consistent CI env for cargo.
- **Homebrew cache** on macOS dmg job.
- **sccache** (`script/ci_install_sccache.sh`, `RUSTC_WRAPPER` in `ci_env.sh`) + `~/.cache/sccache` in cargo cache paths.
- **`minimal_dmg`** workflow input — `fast_dev` only, no embedded `warp-server` compile.

## What still dominates dmg time

`cargo bundle --debug` for the full Warp app — see [`blaze-upstream-gaps.md`](blaze-upstream-gaps.md).