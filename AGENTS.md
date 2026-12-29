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

**RWX auth in Conductor cloud:** the `elviskahoro` org PAT is injected as **`RWX_ACCESS_TOKEN_ELVISKAHORO`** (the `rwx` CLI only reads **`RWX_ACCESS_TOKEN`**). Before any `rwx` command:

```bash
source "$(git rev-parse --show-toplevel)/script/rwx_token.sh"
```

(`script/blaze_rwx_exec` and `script/smoke_rwx_agent_dispatch.sh` source this automatically.)

Refresh with `npx skills@1.5.6 update -p -y` (or `npx skills@1.5.6 add rwx-cloud/skills --skill rwx --skill migrate-from-gha --skill review-gha-migration -y`).

## Blaze dev loop

[Blaze](https://ix.dev/blaze) is the fast incremental Rust compiler for day-to-day **check / build / run / test** on the **warp** fork. Release binaries live in **`vendors/blaze/archives/`** (pin: `vendors/blaze/VERSION`); `script/install_blaze` extracts on first use. Refresh with `./script/vendor_blaze`.

| Command | Purpose |
|---------|---------|
| `./script/blaze check crates/foo` | Typecheck a warp crate (from repo root; runs inside `warp/`) |
| `./script/blaze-tursopg` | Build `tursopg` (blaze on Landlock hosts; else RWX; cargo fallback for `pg_query`) |
| `./script/blaze-gateway` | Blaze on `gateway/` (no warp `[patch]` deps; partial check ok, `cargo build -p warp-gateway` for full CI) |
| `./script/test_blaze_setup.py` | Offline invariants (vendored `warp-workflows`, wrappers) |

**Conductor / Vercel microVM:** hosts often lack **Landlock**, so Blaze refuses build scripts (`GapLandlock`). `./script/blaze` and `./script/blaze-tursopg` detect that and run the same argv in the **RWX** sandbox (`.rwx/sandbox.yml`, `script/blaze_rwx_exec`). Force local Blaze (will fail here) with `BLAZE_FORCE_LOCAL=1`.

**Cloud Computer:** register only [`elviskahoro/warp-agent`](https://github.com/elviskahoro/warp-agent). A few paths under `warp/` are Git LFS (Windows `.pdb`, ONNX). Conductor clones listed repos before org env vars and the install script, so an exhausted LFS budget can fail the build-time checkout; see [oss-hq `conductor-cloud-startup-script-debugging`](https://github.com/elviskahoro/oss-hq/blob/main/skills/conductor-cloud-startup-script-debugging/SKILL.md) (symptom 4).

**cargo** remains the default for presubmit (clippy, fmt, nextest), release bundles, and `--features` builds.

**warp/** workspace: Blaze rejects `[patch.crates-io]` (`UnsupportedPatchSource`) and many `git` workspace deps until those are vendored like `warp-workflows`. Use `./script/blaze-gateway` or cargo for the GraphQL gateway; use cargo/nextest for the full Warp app until Blaze catches up.

**Server stack (no Mojo):** `./script/run_embedded_stack.sh` (`warp-server` = tursopg + DBOS + `warp-core` + `warp-gateway`). Client: `./script/run_warp_embedded.sh` (sets `WARP_EMBEDDED=1`). Verify: `./script/check_rust_server.sh`. Layout: [`docs/rust-embedded-server.md`](docs/rust-embedded-server.md).

Turso-specific Blaze/DBOS notes: `turso/AGENTS.md`, `turso/docs/postgres/BLAZE.md`.

## macOS Warp DMG & Dagger — **Depot CI**

We **rely on [Depot CI](https://depot.dev/docs/ci/overview)** for unsigned **`warp.dmg`** / `WarpOss.app` builds and for **`dagger check`** in CI. Workflows live under **`.depot/workflows/`** (not only `.github/workflows/`). GitHub Actions on `macos-latest` is a fallback when Depot is unavailable; do not add RWX or remote Mac VM paths for dmg builds.

| Workflow (Depot CI) | Purpose |
| --- | --- |
| [`.depot/workflows/warp-dagger-depot.yml`](.depot/workflows/warp-dagger-depot.yml) | **`dagger check`** on `depot-ubuntu-24.04-4` (install CLI via `./script/install_dagger_gha.sh`) → **`build-warp-dmg`** on `depot-macos-26` |
| [`.depot/workflows/warp-macos-preview.yml`](.depot/workflows/warp-macos-preview.yml) | Dmg only on `depot-macos-latest` (no Dagger job) |

**Docs:** [`docs/dagger-depot.md`](docs/dagger-depot.md) (Depot + Dagger), [`docs/dagger-macos-build.md`](docs/dagger-macos-build.md) (host script, legacy GHA).

**Dagger module:** `warp-macos` (`dagger.toml`) — `dagger check --warp-macos` validates workspace layout on Linux; the real bundle runs on **macOS** via `./script/build_warp_macos_host.sh` → `.context/out/warp.dmg`.

**Agents / developers:**

```bash
brew install depot/tap/depot && depot login   # once; GitHub Code Access app on elviskahoro/warp-agent
depot ci run --workflow .depot/workflows/warp-dagger-depot.yml --follow
depot ci artifacts list <run-id> -o json      # download warp-dmg after success
```

Migrate or refresh Depot workflows from GHA: `depot ci migrate workflows`. **Org-only:** [`.github/workflows/warp-dagger-depot.yml`](.github/workflows/warp-dagger-depot.yml) uses Depot GHA runners with `runs-on: …,dagger=1.0.0` ([Dagger ❤️ Depot](https://dagger.io/blog/dagger-and-depot/)); personal repos use Depot CI instead.

**Local Mac (no Depot):** `./script/build_warp_macos.sh` → optional `dagger check` + `./script/build_warp_macos_host.sh`.