# Agent dispatch: Dagger flow (local + RWX)

Monorepo: [elviskahoro/warp-agent](https://github.com/elviskahoro/warp-agent) (RWX clones via `.rwx/agent-run.yml` / `.rwx/sandbox.yml`).

All agent runs share one Dagger pipeline in `warp-dispatch-flow/`:

- `run_dagger_flow` — container, optional git clone, harness-support callbacks, prompt execution stub
- `warp-agent-dispatch` — CLI used inside RWX sandboxes

## Modes

| `WARP_DISPATCH_MODE` | Behavior |
| --- | --- |
| `embedded` (default on `warp-server`) | DBOS workflow `agent_dagger_dispatch` → in-process `dagger-sdk` |
| `rwx` / `cloud` | `rwx dispatch` → remote runs `warp-agent-dispatch` → same `run_dagger_flow` |

Cloud does **not** reimplement the pipeline; RWX only provides the sandbox. The RWX task should read `agent-run-params-json` (or `WARP_AGENT_RUN_PARAMS_JSON`) and exec:

```bash
warp-agent-dispatch
```

## RWX task params

`RwxDispatcher` passes:

- `flow=dagger`
- `dispatch-bin=<path>`
- `agent-run-params-json=<serde AgentRunParams>`

plus legacy `run-id`, `prompt`, `repo`, etc.

## Environment

- `WARP_CORE_URL` / `CORE_URL` — harness-support target (default `http://127.0.0.1:8081`)
- `WARP_AGENT_CONTAINER_IMAGE` — Dagger base image (default `alpine:3.20`)
- `WARP_AGENT_DISPATCH_BIN` — binary name for RWX (default `warp-agent-dispatch`)

## Build

```bash
cargo build --manifest-path server/Cargo.toml -p warp-server
cargo build --manifest-path warp-dispatch-flow/Cargo.toml -p warp-agent-dispatch
```

## RWX sandbox smoke

`.rwx/agent-run.yml` defines dispatch key `agent-run` (same params as `RwxDispatcher`) and a CLI target for local iteration:

```bash
source script/rwx_token.sh   # Conductor cloud: uses RWX_ACCESS_TOKEN_ELVISKAHORO
./script/smoke_rwx_agent_dispatch.sh
```

Uses `rwx run` with a git patch (no push required). Sets `WARP_SKIP_HARNESS_CALLBACKS` because warp-core is not reachable from the remote sandbox. After merge, `rwx dispatch agent-run --ref main --wait ...` uses the same workflow for cloud dispatch.