# Dagger on Depot (single CI pipeline)

One workflow — **`warp-dagger-depot`** — runs the same Dagger + macOS steps on **Depot CI** and **GitHub Actions**.

| Copy | How it runs |
|------|-------------|
| [`.depot/workflows/warp-dagger-depot.yml`](../.depot/workflows/warp-dagger-depot.yml) | `depot ci run --workflow .depot/workflows/warp-dagger-depot.yml --follow` |
| [`.github/workflows/warp-dagger-depot.yml`](../.github/workflows/warp-dagger-depot.yml) | `push` to `main` or **workflow_dispatch** |

Keep both files identical (refresh: `cp .github/workflows/warp-dagger-depot.yml .depot/workflows/` or `depot ci migrate workflows`).

## Pipeline

| Job | Runner (default) | Entry script |
|-----|------------------|--------------|
| **dagger-check** | `depot-ubuntu-24.04-4` | [`script/ci_dagger_check.sh`](../script/ci_dagger_check.sh) → `dagger check` (**warp-macos** `workspaceLayout`) |
| **blaze-typecheck** | `depot-ubuntu-24.04-4` | [`script/ci_blaze_depot.sh`](../script/ci_blaze_depot.sh) → Linux Blaze sweep |
| **blaze-typecheck-macos** | `depot-macos-26` | [`script/ci_blaze_macos.sh`](../script/ci_blaze_macos.sh) → macOS Blaze sweep + `app` partial |
| **build-warp-dmg** | `depot-macos-26` | [`script/ci_build_warp_dmg.sh`](../script/ci_build_warp_dmg.sh) → **`.context/out/warp.dmg`** (skip via `build_dmg=false`) |

Fast dispatch (no dmg): `depot ci dispatch ... --workflow warp-dagger-depot.yml --ref <branch> -f build_dmg=false` (if supported) or use workflow input in Depot UI.

The macOS bundle uses Xcode / `cargo bundle` on the host; it does not run inside the Linux Dagger engine.

## Caching (`actions/cache@v4`)

Depot CI runs the same workflow YAML as GitHub Actions, including cache steps:

| Job | Paths | Cache key inputs |
|-----|--------|------------------|
| **dagger-check** | `.context/bin` (Dagger CLI install) | `script/install_dagger_gha.sh` |
| **build-warp-dmg** | `~/.cargo/registry`, `~/.cargo/git`, `warp/target` | `Cargo.lock`, `warp/Cargo.lock`, `warp/rust-toolchain.toml` |

First run on a new lockfile/toolchain is a cold build; later runs on the same branch restore prior artifacts when the primary key matches, or partial registry/target data via `restore-keys`.

## Runner labels (optional)

GitHub repository **variables** override defaults without forking the workflow:

| Variable | Default | Example override |
|----------|---------|------------------|
| `WARP_CI_LINUX_RUNNER` | `depot-ubuntu-24.04-4` | `depot-ubuntu-24.04-4,dagger=1.0.0` (org + [Depot Dagger sidecar](https://dagger.io/blog/dagger-and-depot/)) |
| `WARP_CI_MACOS_RUNNER` | `depot-macos-26` | `macos-latest` (no Depot Mac) |

[`script/ci_dagger_check.sh`](../script/ci_dagger_check.sh) installs the Dagger CLI when it is not already on `PATH` (Depot CI without the sidecar label).

## Prerequisites

1. **Depot** connected to the repo ([Depot CI overview](https://depot.dev/docs/ci/overview)).
2. For org repos using Depot on GHA: [GitHub Actions quickstart](https://depot.dev/docs/github-actions/quickstart) and optional **Dagger Cloud** token in Depot (**CI Runners → Dagger**).
3. Optional secret **`DAGGER_CLOUD_TOKEN`** on GitHub for Cloud traces during `dagger check`.

Personal GitHub accounts cannot use Depot’s GHA runner labels on github.com; use **`depot ci run`** with `.depot/workflows/` instead.

## Download `warp.dmg`

Artifacts are **`upload-artifact` ZIPs** (contains `warp.dmg`). Do not `open` the download directly as a `.dmg` — unzip first. Full flow for agents: **`.agents/skills/depot-download-warp-dmg/SKILL.md`**.

**Depot CI (canonical for this repo):**

```bash
depot ci workflow list --repo elviskahoro/warp-agent --status finished -n 5 --output json
depot ci artifacts list <run-id>
depot ci artifacts download <artifact-id> --output-file warp-dmg.zip
unzip -o warp-dmg.zip && open warp.dmg
```

**GitHub Actions** (may stay queued on personal accounts; prefer Depot CI):

```bash
gh run list -R elviskahoro/warp-agent --workflow=warp-dagger-depot.yml
gh run download -R elviskahoro/warp-agent <run-id> -n warp-dmg
unzip -o warp.dmg.zip && open warp.dmg   # gh also delivers a zip; name may vary
```

## Legacy workflows

- **`warp-macos-preview`** — deprecated; `workflow_dispatch` only, `macos-latest`, dmg-only (no Dagger job). Prefer **`warp-dagger-depot`**.

## Local

```bash
dagger check                          # same as CI check job (needs container runtime)
./script/build_warp_macos_host.sh     # Mac only
./script/build_warp_macos.sh          # Mac: optional check + host build
```

See also [`dagger-macos-build.md`](dagger-macos-build.md).