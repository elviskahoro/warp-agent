# macOS Warp build (Dagger + host Xcode)

macOS builds run **on a Mac** (GitHub Actions `macos-15` or your machine). There is **no** remote Mac guest, Mac Studio, or `Mac.tenant` path in this repo.

## GitHub Actions

Workflow: [`.github/workflows/warp-macos-preview.yml`](../.github/workflows/warp-macos-preview.yml) — [runs on GitHub](https://github.com/elviskahoro/warp-agent/actions/workflows/warp-macos-preview.yml)

**Org + Depot:** [Dagger on Depot](dagger-depot.md) → [`.github/workflows/warp-dagger-depot.yml`](../.github/workflows/warp-dagger-depot.yml) (`dagger check` on Depot’s engine, dmg on `depot-macos-26`).

1. `dagger check --warp-macos` — module **`warp-macos`** (`workspaceLayout`)
2. `./script/build_warp_macos_host.sh` — `./script/bundle` → **`.context/out/warp.dmg`** (+ `.app` tarball)

Optional secret **`DAGGER_CLOUD_TOKEN`** for Cloud traces on `dagger check`.

| Script | Role |
| --- | --- |
| `script/install_dagger_gha.sh` | Dagger CLI in `.context/bin` |
| `script/dagger_macos_gha_smoke.sh` | Xcode + `dagger check` |
| `script/build_warp_macos_gha.sh` | Check + host build |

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