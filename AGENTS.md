# warp-agent

**Canonical repository:** [elviskahoro/warp-agent](https://github.com/elviskahoro/warp-agent)

Embedded stack: `warp/` + `turso/` + `dbos-rust/` subtrees (see `docs/maintainer.md`).

## ⛔ BUILD RULE — DEPOT, ALWAYS

**We ALWAYS build with Depot. No exceptions.**
Build, test, and verify every Warp app change through **Depot CI** — pipeline **`warp-dagger-depot`** (`.depot/workflows/warp-dagger-depot.yml`), via **`depot ci dispatch`** (details in the Depot CI section below).

## ⛔ DEPOT CACHE RULE — DISPATCH, ALWAYS (no exceptions)

**Every Depot build — Warp app and everything else in this repo — goes through `depot ci dispatch` on a pushed branch. Never `depot ci run`.**

```bash
git add -A && git commit -m "<change>" && git push -u origin <branch>
# Fast Rust gate (defaults: blaze only — see docs/ci-speed.md)
depot ci dispatch --repo elviskahoro/warp-agent \
  --workflow warp-dagger-depot.yml --ref <branch>
# Or fastest Linux-only: --workflow warp-ci-fast.yml
# Warm caches: ./script/warm_depot_caches.sh <ref>
# Release dmg: add --input build_dmg=true --input run_dagger=true
# Faster dmg smoke: --input build_dmg=true --input minimal_dmg=true
depot ci status <run-id> --wait   # or watch in the Depot UI
```

- Why: inline `depot ci run` executes in an **ephemeral per-run cache scope** — `actions/cache` restore-misses and saves fail ("Unable to reserve cache"), so every inline run is a cold build (no `~/.cargo` registry/`warp/target` restore). Dispatched/push runs sit in **branch cache scope** (restore from default-branch cache, save to branch cache) and hit the ~3.7 GB cargo cache.
- This applies to **all** workflows moved to Depot CI, not just `warp-dagger-depot`: dispatch (or push) is the default trigger; inline `depot ci run` only when the user explicitly asks for a throwaway uncached run.
- Dispatch needs the code **committed and pushed** on the target ref first — untracked/uncommitted changes are silently absent from dispatched runs (and inline-run patches miss untracked files too).
- Never fall back to local builds to dodge the commit/push step.

- **Never** treat local `cargo build` / `cargo test` / Blaze as the build of record for the Warp app. Local toolchains here are unreliable (e.g. Homebrew `protoc`/abseil breaks build scripts before app code compiles) — a local failure is an environment fact, not a code result, and never a reason to stop.
- **Cargo tests for `warp-core` + `warp-gateway` always run via Depot** — pipeline **`warp-rust-tests`** (`.depot/workflows/warp-rust-tests.yml`, runs `script/ci_rust_tests.sh`): `depot ci run --workflow .depot/workflows/warp-rust-tests.yml --follow` (manual only — no auto-run on push/merge to `main`). Never cite a local `cargo test -p warp-core/-p warp-gateway` as proof; local runs are iteration only.
- Local Blaze/cargo are fine for fast iteration and lint/format only. They do **not** prove the app builds.
- Local-Mac build (`script/build_warp_macos.sh`) is a fallback **only** when the user explicitly asks for a local build.
- No RWX or remote-Mac-VM paths for dmg builds. Depot only.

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

## Secrets (Infisical) & Linear — read before hunting for keys

**Do not conclude a secret is missing from a root-only Infisical search.** In Conductor cloud workspaces the Infisical machine token for the **AI project** is injected as `INFISICAL_TOKEN_AI` + `INFISICAL_PROJECT_ID_AI`, and most secrets live in **folders**, not the root — a root `export`/`secrets get` shows none of them. The personal folder is **`/elviskahoro`** (seen via `infisical secrets folders get --path /`); `LINEAR_API_KEY` lives at `/elviskahoro` in `dev`, not at `/`.

Before saying any key is absent, search folders (names only, never print values):

```bash
infisical secrets folders get --token "$INFISICAL_TOKEN_AI" --projectId "$INFISICAL_PROJECT_ID_AI" --env dev --path / -o json
infisical export --token "$INFISICAL_TOKEN_AI" --projectId "$INFISICAL_PROJECT_ID_AI" --env dev --path /elviskahoro --format json \
  | python3 -c "import sys,json; print([x['key'] for x in json.load(sys.stdin)])"
```

**Linear:** use Elvis's Python SDK **`gtm-linear`** ([elviskahoro/sdk-python-linear](https://github.com/elviskahoro/sdk-python-linear), PyPI `gtm-linear`) + Infisical — **not** the TypeScript `@linear/sdk`, not the web UI, not the (often unavailable) Linear MCP read tools. `script/linear_token.sh` (mirrors `script/rwx_token.sh`) exports `LINEAR_API_KEY` from Infisical path `/elviskahoro`; `script/linear/issue.py` fetches an issue via `LinearClient` + `LinearQueries.get_issue`:

```bash
python3 -m venv script/linear/.venv && script/linear/.venv/bin/pip install -r script/linear/requirements.txt  # once
source "$(git rev-parse --show-toplevel)/script/linear_token.sh" || exit 1
script/linear/.venv/bin/python script/linear/issue.py MSG-3419
```

Never commit keys, never print secret values, and never invent placeholder tokens. If a key genuinely isn't in any folder, say which paths/envs you searched.

## RWX skills

Installed in `.agents/skills/` (from `rwx-cloud/skills`, pinned in `skills-lock.json`): `rwx`, `migrate-from-gha`, `review-gha-migration`. Read **`rwx`** before editing anything under `.rwx/`; run `rwx lint` on every config change. Agent dispatch and Blaze sandboxes: `docs/agent-dispatch.md`, `.rwx/sandbox.yml`, `.rwx/agent-run.yml`.

**RWX auth in Conductor cloud:** the `elviskahoro` org PAT is injected as **`RWX_ACCESS_TOKEN_ELVISKAHORO`** (the `rwx` CLI only reads **`RWX_ACCESS_TOKEN`**). Before any `rwx` command:

```bash
source "$(git rev-parse --show-toplevel)/script/rwx_token.sh"
```

(`script/blaze_rwx_exec` and `script/smoke_rwx_agent_dispatch.sh` source this automatically.)

Refresh with `npx skills@1.5.6 update -p -y` (or `npx skills@1.5.6 add rwx-cloud/skills --skill rwx --skill migrate-from-gha --skill review-gha-migration -y`).

## Blaze dev loop

[Blaze](https://ix.dev/blaze) is the fast incremental Rust compiler for day-to-day **check / build / run / test** on the **warp** fork. **Local iteration only — not the build of record. The Warp app is always built/verified on Depot (see BUILD RULE at top).** Installed via the upstream installer at [ix.dev/blaze/install](https://ix.dev/blaze/install) (`curl -fsSL https://ix.dev/blaze | sh`), pinned to `vendors/blaze/VERSION`; `script/install_blaze` runs it into `~/.blaze/bin` on first use (`BLAZE_REFRESH=1` re-runs it) and falls back to the vendored archives in `vendors/blaze/archives/` offline. Refresh the pin with `./script/vendor_blaze`.

| Command | Purpose |
|---------|---------|
| `./script/blaze check crates/foo` | Typecheck a warp crate (from repo root; runs inside `warp/`) |
| `./script/blaze_warp_incremental.sh` | Local sweep of leaf + core crates (partial ok on aws-lc-sys / Metal / cynic upstream limits) |
| `./script/ci_blaze_depot.sh` | Linux Depot sweep (`blaze-typecheck` job) |
| `./script/ci_blaze_macos.sh` | macOS Depot sweep (`blaze-typecheck-macos`) |
| `./script/ci_blaze_gateway_tests.sh` | Linux `blaze-gateway test` + `warp-core` check (`warp-rust-tests`) |
| `./script/blaze-tursopg` | Build `tursopg` with blaze locally (cargo fallback for `pg_query` inside `turso/scripts/blaze-tursopg.sh`) |
| `./script/blaze-gateway` | Blaze on `gateway/` (no warp `[patch]` deps; partial check ok, `cargo build -p warp-gateway` for full CI) |
| `./script/test_blaze_setup.py` | Offline invariants (vendored `warp-workflows`, wrappers) |

**Local only — never RWX.** Blaze wrappers (`script/blaze`, `script/blaze-gateway`, `script/blaze-tursopg`) always run blaze on the local host; `script/blaze_landlock_available` treats non-Linux hosts (macOS) as local-capable (Landlock is Linux-only). On Linux hosts without Landlock blaze itself fails with `GapLandlock` — use Depot CI there, not a remote sandbox. `BLAZE_FORCE_LOCAL=1` forces the local probe to pass.

**Cloud Computer:** register only [`elviskahoro/warp-agent`](https://github.com/elviskahoro/warp-agent). A few paths under `warp/` are Git LFS (Windows `.pdb`, ONNX). Conductor clones listed repos before org env vars and the install script, so an exhausted LFS budget can fail the build-time checkout; see [oss-hq `conductor-cloud-startup-script-debugging`](https://github.com/elviskahoro/oss-hq/blob/main/skills/conductor-cloud-startup-script-debugging/SKILL.md) (symptom 4).

**cargo** remains the default for presubmit lint/format checks (clippy, fmt), release bundles, and `--features` builds — but **not** for building/verifying the Warp app or for `warp-core`/`warp-gateway` tests. Those are always Depot (BUILD RULE at top).

**warp/** workspace: Blaze rejects `[patch.*]` tables outright (`UnsupportedPatchSource`/`UnsupportedPatchRegistry`) and any `git` workspace dep (`GitDependency`), so **all** former git deps and `[patch.crates-io]` git pins are vendored as path deps under `vendors/` (see `vendors/BLAZE-VENDORED.md`) — keep `warp/Cargo.toml` git-free and patch-free or blaze breaks for everyone. `vendors/` is excluded from the repo-root workspace in the root `Cargo.toml` (nested-workspace inheritance capture). Known remaining upstream blaze limits: gateway check is partial (async-graphql derives + ring/psm `cc` build scripts, trackers #374/#375 in SanhedrinTech/ai) and cynic-using crates (#376). Use `./script/blaze-gateway` for the GraphQL gateway; for the full Warp app build, **always Depot CI** (`warp-dagger-depot`) — never local cargo/nextest as proof it builds. Blaze-in-Depot: **`warp-dagger-depot`** runs **`blaze-typecheck`** (Linux) and **`blaze-typecheck-macos`** in parallel with the dmg; dispatch with **`build_dmg=false`** for a blaze-only fast run. **`warp-rust-tests`** adds parallel **`blaze-gateway-tests`**. Upstream limits: [`docs/blaze-upstream-gaps.md`](docs/blaze-upstream-gaps.md). Blaze does **not** replace the macOS `cargo bundle` yet (features, signing, AOT).

**Server stack (no Mojo):** `./script/run_embedded_stack.sh` (`warp-server` = tursopg + DBOS + `warp-core` + `warp-gateway`). Client: `./script/run_warp_embedded.sh` or `./warp/script/run` on OSS (enables `embedded_warp_stack`: local login, Warp Drive, workflows, agent against the embedded gateway). Verify: `./script/check_rust_server.sh`. Layout: [`docs/rust-embedded-server.md`](docs/rust-embedded-server.md).

Turso-specific Blaze/DBOS notes: `turso/AGENTS.md`, `turso/docs/postgres/BLAZE.md`.

## macOS Warp DMG & Dagger — **Depot CI**

We **rely on [Depot CI](https://depot.dev/docs/ci/overview)** for unsigned **`warp.dmg`** / `WarpOss.app` builds and for **`dagger check`**. One pipeline — **`warp-dagger-depot`** — is duplicated in **`.github/workflows/`** and **`.depot/workflows/`** (keep in sync); both call **`script/ci_dagger_check.sh`** then **`script/ci_build_warp_dmg.sh`**. Do not add RWX or remote Mac VM paths for dmg builds.

| Workflow | Purpose |
| --- | --- |
| [`.depot/workflows/warp-dagger-depot.yml`](.depot/workflows/warp-dagger-depot.yml) | Depot CI: `depot ci dispatch --workflow warp-dagger-depot.yml --ref <branch>` (see CACHE RULE) |
| [`.github/workflows/warp-dagger-depot.yml`](.github/workflows/warp-dagger-depot.yml) | Same jobs on `push` / `workflow_dispatch` |

Optional repo variables: **`WARP_CI_LINUX_RUNNER`** (default `depot-ubuntu-24.04-4`; org may set `…,dagger=1.0.0` for Depot’s Dagger sidecar), **`WARP_CI_MACOS_RUNNER`** (default `depot-macos-26`).

**Docs:** [`docs/dagger-depot.md`](docs/dagger-depot.md), [`docs/dagger-macos-build.md`](docs/dagger-macos-build.md).

Skill for agents: **`depot-download-warp-dmg`** (`.agents/skills/depot-download-warp-dmg/SKILL.md`) — Depot CI status, artifact download (ZIP → unzip → `warp.dmg`), GHA vs Depot pitfalls.

**Agents: we build with Depot — always.** Build, test, and verify Warp app changes through Depot CI (`warp-dagger-depot`, below) or by pushing and watching that workflow; do not spend turns on local `cargo build` / `cargo test` for the Warp app. Local toolchains here are unreliable for it (e.g. Homebrew `protoc`/abseil dylib version mismatch breaks `warp_multi_agent_api`'s build script before any app code compiles) — a local cargo failure is an environment fact, not a code result, and not a reason to stop. The local-Mac build below is a fallback only when the user explicitly asks for a local build.

**Dagger module:** `warp-macos` (`dagger.toml`) — `dagger check` / `dagger check --warp-macos` runs `workspaceLayout` on Linux; the Xcode bundle is **macOS-only** via `build_warp_macos_host.sh` → `.context/out/warp.dmg`.

**Agents / developers:**

```bash
brew install depot/tap/depot && depot login   # once; GitHub Code Access app on elviskahoro/warp-agent
git push -u origin <branch>   # commit first — dispatch runs pushed code only
depot ci dispatch --repo elviskahoro/warp-agent --workflow warp-dagger-depot.yml --ref <branch>
depot ci artifacts list <run-id>                # then artifacts download <id> (artifact is a ZIP — see skill)
gh run download -R elviskahoro/warp-agent <run-id> -n warp-dmg   # GitHub Actions artifact (also zipped)
```

Refresh Depot copy: `cp .github/workflows/warp-dagger-depot.yml .depot/workflows/` or `depot ci migrate workflows`. Legacy dmg-only fallback: **`warp-macos-preview`** (`workflow_dispatch`, `macos-latest`).

**Local Mac (no Depot):** `./script/build_warp_macos.sh` → optional `dagger check` + `./script/build_warp_macos_host.sh`.