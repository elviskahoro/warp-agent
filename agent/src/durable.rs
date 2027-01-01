//! DBOS durable execution layer.
//!
//! This dbos-rust fork has no Actor/DurableObject type; the durable-object
//! pattern here is: one long-lived, deterministically-named **workflow**
//! per chat turn (the "object"), a checkpointed **step** for the LLM call,
//! and a DBOS **stream** carrying reply tokens from the workflow to readers
//! (the Warp UI shim) outside the workflow.
//!
//! ```text
//! Warp submit ──► AgentService::run_turn ──► workflow `warp_agent_chat`
//!   id = warp-agent-{conversation_id}-{request_id}      (durable object)
//!     step `llm_reply`:  streams OpenAI-compatible tokens,
//!                        write_stream("tokens", TokenDelta{index, text})
//!     close_stream("tokens") ──► returns full reply text
//! Warp shim ◄── StreamReader<TokenDelta> (durable, resumable by offset)
//! ```
//!
//! Crash/replay semantics: if the process dies mid-step, DBOS reruns the
//! step; token indices restart at 0 and readers dedupe by index (see the
//! Warp shim). Once the step completes its result is checkpointed and
//! never re-calls the LLM on replay. Cancelling the UI-facing read does
//! not cancel the workflow — the reply stays durable in the stream.

use std::sync::Arc;

use dbos::{Config as DbosConfig, EngineOnly, ReadStreamOptions, StartOptions, WorkflowRef, DBOS};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::{ChatClient, ChatMessage, Error};

pub const WORKFLOW_NAME: &str = "warp_agent_chat";
pub const STREAM_KEY: &str = "tokens";
pub const APP_NAME: &str = "warp-agent-engine";

/// One chat turn. Serialized into DBOS as the workflow input, so it must
/// never carry secrets: API key / endpoint config is read from the
/// environment inside the step, not passed through here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatTurnInput {
    pub conversation_id: String,
    pub request_id: String,
    /// Full history including the final user message.
    pub history: Vec<ChatMessage>,
}

/// One streamed reply chunk on the workflow's DBOS stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenDelta {
    pub index: u64,
    pub text: String,
}

/// Reader for one turn's durable token stream. Re-exported so Warp-side
/// consumers name `dbos::StreamReader<TokenDelta>` without depending on
/// the `dbos` crate directly.
pub type TokenStreamReader = dbos::StreamReader<TokenDelta>;

/// Deterministic durable-object id for one turn. Re-submitting the same
/// turn (retry, replay, double Cmd-Enter) joins the same workflow instead
/// of starting a second LLM call.
pub fn workflow_id(conversation_id: &str, request_id: &str) -> String {
    format!("warp-agent-{conversation_id}-{request_id}")
}

fn map_err<E>(error: E) -> dbos::Error
where
    E: std::fmt::Display,
{
    dbos::Error::InvalidArgument {
        operation: WORKFLOW_NAME.into(),
        detail: error.to_string(),
    }
}

/// The `llm_reply` step body: stream the reply, publishing each chunk to
/// the workflow's durable stream as it arrives. Returns the full reply.
async fn call_llm_and_publish(history: Vec<ChatMessage>) -> Result<String, Error> {
    let client = ChatClient::from_env()?;
    // The step runs to completion durably; nothing owns the cancel sender,
    // so the stream is never cancelled from here. It drops when the step ends.
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
    let mut tokens = client.stream_chat(history, cancel_rx).await?;
    let mut reply = String::new();
    let mut index: u64 = 0;
    while let Some(token) = tokens.next().await {
        let text = token?;
        if text.is_empty() {
            continue;
        }
        reply.push_str(&text);
        dbos::write_stream(STREAM_KEY, &TokenDelta { index, text })
            .await
            .map_err(|e: dbos::Error<EngineOnly>| Error::Dbos(e.to_string()))?;
        index += 1;
    }
    drop(cancel_tx);
    Ok(reply)
}

pub fn register_chat_workflow(
    dbos: &DBOS,
) -> Result<WorkflowRef<ChatTurnInput, String, EngineOnly>, Error> {
    dbos.register_workflow(WORKFLOW_NAME, |input: ChatTurnInput| async move {
        let history = input.history.clone();
        let reply = dbos::step("llm_reply", move || {
            let history = history.clone();
            async move { call_llm_and_publish(history).await.map_err(map_err) }
        })
        .await?;
        dbos::close_stream(STREAM_KEY).await?;
        Ok::<String, dbos::Error>(reply)
    })
    .map_err(|e| Error::Dbos(e.to_string()))
}

/// Launched DBOS instance + the registered chat workflow. One per process.
pub struct AgentService {
    dbos: Arc<DBOS>,
    workflow: WorkflowRef<ChatTurnInput, String, EngineOnly>,
}

impl AgentService {
    /// Connect to the DBOS system database at `database_url` (a Postgres
    /// URL; in this repo the embedded tursopg instance serves it, see
    /// `server/src/embedded_stack.rs`), register, and launch DBOS.
    pub async fn launch(database_url: impl Into<String>) -> Result<Self, Error> {
        let app_version =
            std::env::var("WARP_AGENT_APP_VERSION").unwrap_or_else(|_| "1.0.0".into());
        let config = DbosConfig {
            app_version: Some(app_version),
            ..DbosConfig::new(APP_NAME, database_url.into())
        };
        let dbos = Arc::new(DBOS::new(config));
        let workflow = register_chat_workflow(&dbos)?;
        dbos.launch().await.map_err(|e| Error::Dbos(e.to_string()))?;
        Ok(Self { dbos, workflow })
    }

    /// Start (or join, on a duplicate deterministic id) the durable chat
    /// workflow for one turn, and return a handle plus a stream reader
    /// positioned at the start of its token stream.
    pub async fn run_turn(
        &self,
        input: ChatTurnInput,
    ) -> Result<(dbos::WorkflowHandle<String, EngineOnly>, TokenStreamReader), Error>
    {
        let id = workflow_id(&input.conversation_id, &input.request_id);
        let handle = match self
            .workflow
            .start_with(
                input,
                StartOptions { workflow_id: Some(&id), ..Default::default() },
            )
            .await
        {
            Ok(handle) => handle,
            // Deterministic id already exists (retry/replay): join it.
            Err(_) => self
                .dbos
                .retrieve_workflow::<String, EngineOnly>(&id)
                .map_err(|e| Error::Dbos(e.to_string()))?,
        };
        let reader = self.dbos.read_stream::<TokenDelta>(
            &id,
            STREAM_KEY,
            ReadStreamOptions { polling_interval: None, timeout: None },
        );
        Ok((handle, reader))
    }
}
