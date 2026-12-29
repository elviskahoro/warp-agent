# Dagger on Depot (GitHub Actions)

This follows the [Dagger ❤️ Depot](https://dagger.io/blog/dagger-and-depot/) integration: one label change gives you a Depot runner plus a **persistent Dagger Engine** next to it.

Workflows:

- **Depot CI (personal repo):** [`.depot/workflows/warp-dagger-depot.yml`](../.depot/workflows/warp-dagger-depot.yml) — created via `depot ci migrate`
- **GitHub Actions + Depot runners (org repo):** [`.github/workflows/warp-dagger-depot.yml`](../.github/workflows/warp-dagger-depot.yml)

## How this repo uses it

| Job | Runner | What runs |
|-----|--------|-----------|
| **dagger-check** | `depot-ubuntu-24.04-4,dagger=1.0.0` | `dagger check` → module **`warp-macos`** (`workspaceLayout`) on the Depot-backed engine with cache |
| **build-warp-dmg** | `depot-macos-26` | `./script/build_warp_macos_host.sh` → **`.context/out/warp.dmg`** (Xcode / `cargo bundle`; cannot run inside the Linux Dagger engine) |

So: **Dagger in Depot** for pipeline checks and cache; **Depot macOS** for the actual `.dmg`.

## Prerequisites

1. **GitHub organization** repo — [Depot GHA runners do not support personal accounts](https://depot.dev/docs/github-actions/overview). Until the repo is under an org, use [`.github/workflows/warp-macos-preview.yml`](../.github/workflows/warp-macos-preview.yml) on `macos-latest` instead.
2. [Depot](https://depot.dev) account — connect **GitHub Actions** to your org ([quickstart](https://depot.dev/docs/github-actions/quickstart)).
3. **Dagger Cloud** token in Depot: dashboard → **CI Runners** → **Dagger** → **Add token** ([Depot Dagger docs](https://depot.dev/docs/github-actions/integrations/dagger)).

Depot marks the Dagger sidecar integration as **deprecated** in their docs; it still matches the blog flow. If it is removed from your plan, run `dagger check` on a normal `depot-ubuntu-*` runner with a self-managed engine or keep GitHub-hosted Linux for checks only.

## Pin engine version

`runs-on` must include the engine version your CLI expects, for example:

```yaml
runs-on: depot-ubuntu-24.04-4,dagger=1.0.0
```

Bump `DEPOT_DAGGER_ENGINE_VERSION` in `warp-dagger-depot.yml` when you upgrade Dagger in this repo.

## Avoid duplicate macOS builds

With `push: main`, **both** `warp-dagger-depot` and `warp-macos-preview` can run. While moving to Depot:

- Disable or remove `push` on `warp-macos-preview.yml`, or
- Drop `push` from `warp-dagger-depot.yml` until the org + Depot app are ready.

## Download `warp.dmg`

After a successful **build-warp-dmg** job:

```bash
gh run watch -R <org>/warp-agent --exit-status
gh run download -R <org>/warp-agent -n warp-dmg
```

## Local

```bash
dagger check          # same as CI check job (needs container runtime)
./script/build_warp_macos_host.sh   # Mac only, produces dmg
```

See also [`dagger-macos-build.md`](dagger-macos-build.md).