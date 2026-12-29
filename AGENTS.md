# warp-agent

Private embedded stack: `warp/` + `turso/` + `dbos-rust/` subtrees (see `README.md`).

## DBOS × Turso compatibility

To see if the **dbos-rust** and **Turso (tursopg)** forks still work together, use the
**`dbos-turso-compat-check`** skill (`.agents/skills/dbos-turso-compat-check/SKILL.md`) or run
`./script/check_dbos_turso_compat.sh standard` from the repo root.

## Blaze dev loop

[Blaze](https://ix.dev/blaze) is the fast incremental Rust compiler for day-to-day **check / build / run / test** on the **warp** fork. Release binaries live in **`vendors/blaze/archives/`** (pin: `vendors/blaze/VERSION`); `script/install_blaze` extracts on first use. Refresh with `./script/vendor_blaze`.

| Command | Purpose |
|---------|---------|
| `./script/blaze check crates/foo` | Typecheck a warp crate (from repo root; runs inside `warp/`) |
| `./script/blaze-tursopg` | Build `tursopg` (blaze on Landlock hosts; else RWX; cargo fallback for `pg_query`) |
| `./script/blaze-gateway` | Blaze on `gateway/` (no warp `[patch]` deps; partial check ok, `cargo build -p warp-gateway` for full CI) |
| `./script/test_blaze_setup.py` | Offline invariants (vendored `warp-workflows`, wrappers) |

**Conductor / Vercel microVM:** hosts often lack **Landlock**, so Blaze refuses build scripts (`GapLandlock`). `./script/blaze` and `./script/blaze-tursopg` detect that and run the same argv in the **RWX** sandbox (`.rwx/sandbox.yml`, `script/blaze_rwx_exec`). Set `RWX_ACCESS_TOKEN` or use org env `RWX_ACCESS_TOKEN_ELVISKAHORO`. Force local Blaze (will fail here) with `BLAZE_FORCE_LOCAL=1`.

**Cloud Computer:** register only [`elviskahoro/warp-agent`](https://github.com/elviskahoro/warp-agent). A few paths under `warp/` are Git LFS (Windows `.pdb`, ONNX). Conductor clones listed repos before org env vars and the install script, so an exhausted LFS budget can fail the build-time checkout; see [oss-hq `conductor-cloud-startup-script-debugging`](https://github.com/elviskahoro/oss-hq/blob/main/skills/conductor-cloud-startup-script-debugging/SKILL.md) (symptom 4).

**cargo** remains the default for presubmit (clippy, fmt, nextest), release bundles, and `--features` builds.

**warp/** workspace: Blaze rejects `[patch.crates-io]` (`UnsupportedPatchSource`) and many `git` workspace deps until those are vendored like `warp-workflows`. Use `./script/blaze-gateway` or cargo for the GraphQL gateway; use cargo/nextest for the full Warp app until Blaze catches up.

Turso-specific Blaze/DBOS notes: `turso/AGENTS.md`, `turso/docs/postgres/BLAZE.md`.