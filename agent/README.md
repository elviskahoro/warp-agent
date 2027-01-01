# warp-agent-engine

From-scratch, chat-only agent engine for Warp. Top-level crate (`agent/` at repo root),
consumed by Warp's app binary as a path dependency (`warp-agent-engine`).

## v1 behavior

- User types in Warp's input editor, submits in agent mode (Cmd-Enter).
- Warp routes the submit through its normal `ai_controller` path; when
  `WARP_AGENT_LOCAL=1`, `warp/app/src/ai/agent/api/impl.rs` swaps the cloud
  multi-agent endpoint for this crate instead.
- Each turn runs as a **DBOS durable workflow** (`warp_agent_chat`, see
  `src/durable.rs`): deterministic workflow id
  `warp-agent-{conversation_id}-{request_id}` (the durable object), a
  checkpointed `llm_reply` step, and a durable `tokens` stream publishing
  each reply chunk. Crash mid-step → DBOS reruns the step; readers dedupe
  republished chunks by index.
- The step streams a reply from any OpenAI-compatible
  `POST {WARP_AGENT_BASE_URL}/chat/completions` (SSE), with prior conversation
  turns Warp already has in the request reconstructed as chat history.
- Replies are translated back into Warp `ResponseEvent`s
  (`Init` → `CreateTask` → user-query echo → `AgentOutput` + append deltas → `Finished`),
  mirroring the local ACP harness in `warp/app/src/ai/agent_sdk/driver/harness/acp/`.
- No tools: nothing is advertised to the model and nothing executes locally.

## Config (environment)

| Var | Default | Meaning |
| --- | --- | --- |
| `WARP_AGENT_LOCAL` | off | `1`/`true` enables local routing in Warp |
| `WARP_AGENT_DATABASE_URL` | required when local | DBOS system-database Postgres URL (embedded tursopg in this repo) |
| `WARP_AGENT_APP_VERSION` | `1.0.0` | DBOS application version |
| `WARP_AGENT_BASE_URL` | `https://api.you.com/v1` | OpenAI-compatible base URL (You.com Inference Router by default) |
| `WARP_AGENT_MODEL` | `glm-5.3-flash` | Model id sent in the request (per-account; `GET {base}/models`) |
| `WARP_AGENT_API_KEY` | falls back to `YDC_API_KEY`, then `OPENAI_API_KEY` | Bearer key |
| `WARP_AGENT_SYSTEM_PROMPT` | unset | Optional prepended system message |

## Run

```bash
WARP_AGENT_LOCAL=1 \
WARP_AGENT_MODEL=glm-5.3-flash \
YDC_API_KEY=... \
./script/build_warp_macos.sh   # or Depot CI (see AGENTS.md BUILD RULE)
```

Then in Warp: Cmd-Enter in agent mode. Replies come from your endpoint, not Warp cloud.

## Test the crate alone

```bash
cargo test --manifest-path agent/Cargo.toml
```
