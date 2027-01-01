//! `warp-agent-engine`: a from-scratch, chat-only agent engine for Warp.
//!
//! v1 scope (deliberately small):
//! - The user types in Warp's input editor and submits in agent mode (Cmd-Enter).
//! - Warp hands the prompt (plus prior-turn history it already has) to this crate.
//! - This crate streams a reply from any OpenAI-compatible
//!   `POST {base_url}/chat/completions` endpoint (Server-Sent Events).
//! - No tools, no shell, no file access. Chat text in, chat text out.
//!
//! Config is environment-driven so no Warp settings plumbing is needed yet.
//! Default endpoint is the You.com Inference Router (OpenAI-compatible
//! `POST https://api.you.com/v1/chat/completions`, SSE streaming):
//! - `WARP_AGENT_BASE_URL`     default `https://api.you.com/v1`
//! - `WARP_AGENT_MODEL`        default `glm-5.3-flash` (per-account; see `GET /v1/models`)
//! - `WARP_AGENT_API_KEY`      falls back to `YDC_API_KEY`, then `OPENAI_API_KEY`
//! - `WARP_AGENT_SYSTEM_PROMPT` optional system message
//! - `WARP_AGENT_LOCAL=1`      opt-in switch read by the Warp-side shim

mod client;
mod durable;

pub use client::{ChatClient, TokenStream};
pub use durable::{
    register_chat_workflow, workflow_id, AgentService, ChatTurnInput, TokenDelta, TokenStreamReader,
    APP_NAME as DBOS_APP_NAME, STREAM_KEY as DBOS_STREAM_KEY, WORKFLOW_NAME as CHAT_WORKFLOW_NAME,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self { role: "system".into(), content: content.into() }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self { role: "user".into(), content: content.into() }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self { role: "assistant".into(), content: content.into() }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("warp-agent: no API key configured (set WARP_AGENT_API_KEY, YDC_API_KEY, or OPENAI_API_KEY)")]
    MissingApiKey,
    #[error("warp-agent: HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("warp-agent: endpoint returned HTTP {status}: {body}")]
    HttpStatus { status: u16, body: String },
    #[error("warp-agent: malformed streaming payload: {0}")]
    Malformed(String),
    #[error("warp-agent: stream cancelled")]
    Cancelled,
    #[error("warp-agent: DBOS durable execution failed: {0}")]
    Dbos(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub system_prompt: Option<String>,
}

impl Config {
    pub const ENV_LOCAL_FLAG: &'static str = "WARP_AGENT_LOCAL";

    /// True when the Warp-side shim should route agent-mode submits here
    /// instead of Warp's cloud multi-agent endpoint.
    pub fn local_routing_enabled() -> bool {
        std::env::var(Self::ENV_LOCAL_FLAG).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    pub fn from_env() -> Result<Self, Error> {
        let api_key = std::env::var("WARP_AGENT_API_KEY")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var("YDC_API_KEY").ok().filter(|v| !v.is_empty()))
            .or_else(|| std::env::var("OPENAI_API_KEY").ok().filter(|v| !v.is_empty()))
            .ok_or(Error::MissingApiKey)?;
        Ok(Self {
            base_url: std::env::var("WARP_AGENT_BASE_URL")
                .unwrap_or_else(|_| "https://api.you.com/v1".into())
                .trim_end_matches('/')
                .into(),
            model: std::env::var("WARP_AGENT_MODEL").unwrap_or_else(|_| "glm-5.3-flash".into()),
            api_key,
            system_prompt: std::env::var("WARP_AGENT_SYSTEM_PROMPT").ok().filter(|v| !v.is_empty()),
        })
    }

    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }

    /// Request body for `/chat/completions`, with the optional system prompt prepended.
    pub fn request_body(&self, history: &[ChatMessage]) -> serde_json::Value {
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(history.len() + 1);
        if let Some(prompt) = &self.system_prompt {
            messages.push(ChatMessage::system(prompt.clone()));
        }
        messages.extend(history.iter().cloned());
        serde_json::json!({
            "model": self.model,
            "messages": messages,
            "stream": true,
        })
    }
}

/// Extract a text delta from one SSE `data:` payload.
/// Returns `Ok(None)` for `[DONE]` / non-data lines, `Ok(Some(text))` for content deltas.
pub fn parse_sse_payload(payload: &str) -> Result<Option<String>, Error> {
    let payload = payload.trim();
    if payload.is_empty() || payload == "[DONE]" {
        return Ok(None);
    }
    let value: serde_json::Value =
        serde_json::from_str(payload).map_err(|e| Error::Malformed(e.to_string()))?;
    let content = value
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("delta"))
        .and_then(|d| d.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or_default();
    Ok(Some(content.to_owned()))
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
