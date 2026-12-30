# All-Rust Warp server (embed)

## Layout

```
warp-server (one process, recommended)
├── embedded tursopg + DBOS (loopback pgwire, data under WARP_DATA_DIR)
├── warp-gateway :8080   GraphQL + messages + SSE + /api/v1 proxy
├── warp-core    :8081   Agent REST API (runs in postgres + DBOS checkpoints)
└── warp-core WS :8082   /sessions/join/<run_id> (session sharing)
```

Separate processes: `cargo run -p warp-core` and `CORE_URL=http://127.0.0.1:8081 cargo run -p warp-gateway`.

## Verify

```bash
./script/check_rust_server.sh        # smoke stack + embedded warp-server + GraphQL + unit tests
./script/run_embedded_stack.sh       # one process: tursopg + DBOS + gateway + core
./script/run_warp_embedded.sh        # Warp OSS client (fast_dev + WARP_EMBEDDED + token) against embedded server
./script/smoke_graphql.sh
cargo test -p warp-core --lib
cargo test -p warp-gateway
cargo build --manifest-path server/Cargo.toml   # full embedded binary
./script/check_dbos_turso_compat.sh e2e
```

## Environment

Same as the old mojo-warp-server + Strawberry gateway: `WARP_SERVER_TOKEN`, `WARP_DATA_DIR`, `WARP_RWX_*`, `WARP_PUBLIC_URL`, `WARP_WS_PORT`, `CORE_URL` (gateway → core). Set **`WARP_EMBEDDED=1`** and the same **`WARP_SERVER_TOKEN`** on the OSS client so it skips Firebase login but still enables Warp Drive, workflows, and agent mode against the local gateway.

## GraphQL (warp-gateway) — full embedded surface

Same SDL as production Warp (`gateway/schema/warp_schema.graphql`, ~5.5k lines): **every** `RootQuery`, `RootMutation`, and `RootSubscription` field is registered and executable on the embedded stack.

| Mechanism | Role |
| --- | --- |
| `sdl_defaults.rs` | Recursive default output values for all output types (parity with Python `gen_schema.default`) |
| `graphql_embedded.rs` | Root stubs + agent/cloud behavior where the client needs real shapes |
| `graphql_fixtures.rs` | Rich `user`, workspaces, billing, LLM picker, environments |
| `overrides.rs` | Core-backed runs, subscriptions, `task` / `taskSecrets` / `executionConfig`, `createAgentTask` |

**Real data (not only defaults):** `user`, `updatedCloudObjects` (incl. MCP gallery + deletion tombstones), `getCloudEnvironments`, `listAIConversations`, `cloudObject`, `task`, `taskSecrets`, `Task.executionConfig`, `createAgentTask` (→ core REST), `updateAgentTask`, `issueTaskIdentityToken`, `prewarmedSandboxConfig`, subscription `warpDriveUpdates`, and the Drive mutations below. All 82 `RootMutation` fields have real local handlers (Drive in `drive_store.rs`; teams/settings/secrets/keys/runners/uploads/AI helpers in `local_mutations.rs`, persisted in `WARP_DATA_DIR/local_state.json`).

**Client endpoint:** `POST https://<host>:8080/graphql/v2?op=<OperationName>` with `Authorization: Bearer <WARP_SERVER_TOKEN>` (or `wk-…` prefix).

**Model provider (sandbox agents):** `taskSecrets.gateway` is resolved from env by `gateway/src/llm_provider.rs`. Explicit `WARP_LLM_*` env always wins; presets only supply defaults.

| Provider (`WARP_LLM_PROVIDER`) | Default base URL | Key env | Default model |
| --- | --- | --- | --- |
| `vercel` (Vercel AI Gateway) | `https://ai-gateway.vercel.sh/v1` | `AI_GATEWAY_API_KEY` (or `VERCEL_AI_GATEWAY_API_KEY`) | `anthropic/claude-sonnet-4.5` |
| `openai` | `https://api.openai.com/v1` | `OPENAI_API_KEY` | — (set `WARP_LLM_MODEL_ID`) |
| `anthropic` | `https://api.anthropic.com/v1` | `ANTHROPIC_API_KEY` | — (set `WARP_LLM_MODEL_ID`) |
| `custom` / unset with `WARP_LLM_GATEWAY_URL` | `WARP_LLM_GATEWAY_URL` (required) | `WARP_LLM_GATEWAY_KEY` | `WARP_LLM_MODEL_ID` |
| unset, no key/URL | legacy local `http://127.0.0.1:8787/v1` | `embedded` placeholder | legacy deployment id |

```bash
WARP_LLM_PROVIDER=vercel AI_GATEWAY_API_KEY=vck_... \
WARP_LLM_MODEL_ID=anthropic/claude-sonnet-4.5 \
  ./script/run_embedded_stack.sh
```

Model slugs are Vercel/AI-Gateway style (`anthropic/…`, `openai/…`, `google/…`); the picker advertises them with the underlying vendor as `provider`. `WARP_LLM_PROTOCOL` overrides the wire protocol string (default `OPENAI_RESPONSES`).

Smoke tests (`gateway/src/graphql_smoke.rs`) run all root queries, all root mutations (SDL-minimal variables), and client-shaped documents in `graphql_queries.rs`.

## Embedded data layer

- **Agent runs** persist in `warp_agent_runs` (tursopg via sqlx); terminal states fire a DBOS `warp_run_checkpoint` workflow.
- **Warp-only `warp-core`** (without `warp-server`) still uses file-backed `WARP_DATA_DIR` unless `WARP_DATABASE_URL` is set.
- **Teams/settings/secrets/runners/uploads** persist in `WARP_DATA_DIR/local_state.json` (teams + members/invites/domain restrictions, managed secrets by owner+name with no plaintext value stored, API keys by uid, runners, file-artifact uploads, user/entitlement-adjacent settings, onboarding status, merkle hashes, object actions).
- **Warp Drive** persists in `WARP_DATA_DIR/drive_objects.json` on the gateway: workflows, folders, notebooks, and generic-string objects (all `GenericStringObjectFormat` values, incl. `JsonEnvVarCollection`, `JsonMCPServer`, `JsonTemplatableMCPServer`, `JsonWorkflowEnum`). Wired mutations: create/update for every object type, `bulkCreateObjects`, `trashObject`/`untrashObject`/`emptyTrash`, `deleteObject` (cascades folder children, tombstoned in `updatedCloudObjects.deletedObjectUids`), `moveObject`, `updateFolder`, guest/link sharing (`addObjectGuests`, `updateObjectGuests`, `removeObjectGuest`, `setObjectLinkPermissions`, `removeObjectLinkPermissions`, `leaveObject` — guests/link state surfaces in `ObjectPermissions`), owner transfer (`transferWorkflowOwner`/`transferNotebookOwner`/`transferGenericStringObjectOwner` — reflected in permissions `space`), and notebook edit-access grab/give-up. `updatedCloudObjects` merges the store with built-in cloud-environment fixtures and serves `mcpGallery` templates (filesystem, GitHub, Vercel); `createManagedMcpClientConfig(s)` resolves a stored MCP server object to URL (`url` key) or COMMAND transport with proxy URL/header passthrough.

## Not yet (outside GraphQL surface)

- Billing is a local stub: `purchaseUsage` succeeds without payment and `stripeBillingPortal` returns a loopback URL; no Stripe checkout exists locally.
- AI generation helpers are deterministic local stand-ins, not model calls: `generateDialogue` echoes the prompt, `generateCommands`/`generateMetadataForCommand` echo the command, and `generateCodeEmbeddings` returns per-fragment success hashes without embedding.
- Referral/invite/onboarding emails are recorded in local state only; nothing is sent.
- Root queries other than the core-backed ones (including `getRunners`, now state-backed) still return SDL defaults where noted in `graphql_embedded.rs`.
- Dagger + DBOS local dispatch on by default; set `WARP_DISPATCH_MODE=rwx` for cloud (`docs/agent-dispatch.md`)