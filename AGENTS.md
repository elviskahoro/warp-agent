# warp-agent

**Canonical repository:** [elviskahoro/warp-agent](https://github.com/elviskahoro/warp-agent)

Embedded stack: `warp/` + `turso/` + `dbos-rust/` subtrees (see `docs/maintainer.md`).

## DBOS × Turso (embedded)

**Architecture and troubleshooting:** [`docs/dbos-turso-embedded.md`](docs/dbos-turso-embedded.md)

- **Turso fork** (`turso/`, branch `dbos-support`) implements Postgres behavior DBOS needs (embedded `turso_pg`, pgwire via `TursoPgServer`).
- **dbos-rust fork** (`dbos-rust/`) is unchanged upstream-style: `sqlx` Postgres client — no Turso crates.
- **Proof in-repo:** `dbos-tursopg-integration/` runs full migrations + `DBOS::launch()` against loopback embedded tursopg.

**Verify forks work together:**

```bash
./script/check_dbos_turso_compat.sh e2e
```

Skill for agents: **`dbos-turso-compat-check`** (`.agents/skills/dbos-turso-compat-check/SKILL.md`). Production wiring of DBOS into `warp/` is separate from this check.

## RWX skills

Installed in `.agents/skills/` (from `rwx-cloud/skills`, pinned in `skills-lock.json`): `rwx`, `migrate-from-gha`, `review-gha-migration`. Read **`rwx`** before editing anything under `.rwx/`; run `rwx lint` on every config change. Agent dispatch and Blaze sandboxes: `docs/agent-dispatch.md`, `.rwx/sandbox.yml`, `.rwx/agent-run.yml`.

Refresh with `npx skills@1.5.6 update -p -y` (or `npx skills@1.5.6 add rwx-cloud/skills --skill rwx --skill migrate-from-gha --skill review-gha-migration -y`).

## Blaze dev loop

[Blaze](https://ix.dev/blaze) is the fast incremental Rust compiler for day-to-day **check / build / run / test** on the **warp** fork. Release binaries live in **`vendors/blaze/archives/`** (pin: `vendors/blaze/VERSION`); `script/install_blaze` extracts on first use. Refresh with `./script/vendor_blaze`.

| Command | Purpose |
|---------|---------|
| `./script/blaze check crates/foo` | Typecheck a warp crate (from repo root; runs inside `warp/`) |
| `./script/blaze-tursopg` | Build `tursopg` (blaze on Landlock hosts; else RWX; cargo fallback for `pg_query`) |
| `./script/blaze-gateway` | Blaze on `gateway/` (no warp `[patch]` deps; partial check ok, `cargo build -p warp-gateway` for full CI) |
| `./script/test_blaze_setup.py` | Offline invariants (vendored `warp-workflows`, wrappers) |

**Conductor / Vercel microVM:** hosts often lack **Landlock**, so Blaze refuses build scripts (`GapLandlock`). `./script/blaze` and `./script/blaze-tursopg` detect that and run the same argv in the **RWX** sandbox (`.rwx/sandbox.yml`, `script/blaze_rwx_exec`). Set `RWX_ACCESS_TOKEN` or use org env `RWX_ACCESS_TOKEN_ELVISKAHORO`. Force local Blaze (will fail here) with `BLAZE_FORCE_LOCAL=1`.

**cargo** remains the default for presubmit (clippy, fmt, nextest), release bundles, and `--features` builds.

**warp/** workspace: Blaze rejects `[patch.crates-io]` (`UnsupportedPatchSource`) and many `git` workspace deps until those are vendored like `warp-workflows`. Use `./script/blaze-gateway` or cargo for the GraphQL gateway; use cargo/nextest for the full Warp app until Blaze catches up.

**Server stack (no Mojo):** `./script/run_embedded_stack.sh` (`warp-server` = tursopg + DBOS + `warp-core` + `warp-gateway`). Client: `./script/run_warp_embedded.sh` (sets `WARP_EMBEDDED=1`). Verify: `./script/check_rust_server.sh`. Layout: [`docs/rust-embedded-server.md`](docs/rust-embedded-server.md).

Turso-specific Blaze/DBOS notes: `turso/AGENTS.md`, `turso/docs/postgres/BLAZE.md`.

## Dagger

macOS `.app`: GHA `macos-15` or local Mac — [`docs/dagger-macos-build.md`](docs/dagger-macos-build.md), `./script/build_warp_macos.sh` (`dagger check --warp-macos` + host Xcode). RWX: agent dispatch only.