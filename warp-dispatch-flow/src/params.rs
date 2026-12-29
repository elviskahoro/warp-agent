//! Inputs shared by local DBOS dispatch and RWX-wrapped cloud dispatch.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentRunParams {
    pub run_id: String,
    pub prompt: String,
    pub title: String,
    pub repo: String,
    pub checkout: String,
    pub harness: String,
    /// warp-core base URL (harness-support callbacks), e.g. `http://127.0.0.1:8081`.
    pub core_base_url: String,
    /// OCI image for the agent container.
    #[serde(default = "default_image")]
    pub image: String,
    /// Skip harness-support HTTP callbacks (RWX smoke without warp-core).
    #[serde(default)]
    pub skip_harness_callbacks: bool,
}

fn default_image() -> String {
    "alpine:3.20".into()
}

impl AgentRunParams {
    pub fn from_dispatch(
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> Self {
        let harness =
            std::env::var("WARP_RWX_HARNESS").unwrap_or_else(|_| "vercel".to_string());
        let core_base_url = std::env::var("WARP_CORE_URL")
            .or_else(|_| std::env::var("CORE_URL"))
            .unwrap_or_else(|_| "http://127.0.0.1:8081".into());
        let image = std::env::var("WARP_AGENT_CONTAINER_IMAGE")
            .unwrap_or_else(|_| default_image());
        let skip_harness_callbacks =
            std::env::var("WARP_SKIP_HARNESS_CALLBACKS").is_ok();
        Self {
            run_id: run_id.to_string(),
            prompt: prompt.to_string(),
            title: title.to_string(),
            repo: repo.to_string(),
            checkout: checkout.to_string(),
            harness,
            core_base_url: core_base_url.trim_end_matches('/').to_string(),
            image,
            skip_harness_callbacks,
        }
    }
}