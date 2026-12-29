# macOS Warp build (Dagger + host Xcode)

macOS builds run **on a Mac** (Depot `depot-macos-26`, GitHub `macos-latest`, or your machine). There is **no** remote Mac guest or RWX path for `.dmg` in this repo.

## CI (Depot + GitHub)

Single pipeline: [`warp-dagger-depot`](dagger-depot.md) — **`.github/workflows/warp-dagger-depot.yml`** and **`.depot/workflows/warp-dagger-depot.yml`** (same content).

1. **`script/ci_dagger_check.sh`** — `dagger check` (module **`warp-macos`**, `workspaceLayout`)
2. **`script/ci_build_warp_dmg.sh`** — Homebrew deps + **`script/build_warp_macos_host.sh`** → **`.context/out/warp.dmg`** (+ `.app` tarball)

Trigger on GitHub: [warp-dagger-depot workflow](https://github.com/elviskahoro/warp-agent/actions/workflows/warp-dagger-depot.yml).

Optional secret **`DAGGER_CLOUD_TOKEN`** for Cloud traces on `dagger check`.

| Script | Role |
| --- | --- |
| `script/ci_dagger_check.sh` | CI Dagger check (Depot + GHA) |
| `script/ci_build_warp_dmg.sh` | CI macOS bundle + dmg |
| `script/install_dagger_gha.sh` | Dagger CLI in `.context/bin` when sidecar CLI absent |
| `script/build_warp_macos_gha.sh` | Local/GHA helper: optional check + host build |

## Local Mac

```sh
curl -fsSL https://dl.dagger.io/dagger/install.sh | sh
./script/build_warp_macos.sh
```

Host build only (skip Dagger checks):

```sh
./script/build_warp_macos_host.sh
```

## Dagger workspace

Only module **`warp-macos`** (Go). See [`dagger-quickstart.md`](dagger-quickstart.md).

```sh
dagger check --warp-macos
```