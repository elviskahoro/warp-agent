//! CLI entrypoint for RWX (and manual runs). Executes the same Dagger flow as local dispatch.

use warp_dispatch_flow::{run_dagger_flow, AgentRunParams};

fn main() -> eyre::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let params = if let Ok(json) = std::env::var("WARP_AGENT_RUN_PARAMS_JSON") {
        serde_json::from_str(&json)?
    } else if let Ok(json) = std::env::var("AGENT_RUN_PARAMS_JSON") {
        serde_json::from_str(&json)?
    } else {
        AgentRunParams::from_dispatch(
            &required_env("RUN_ID")?,
            &required_env("PROMPT")?,
            &std::env::var("TITLE").unwrap_or_else(|_| "agent".into()),
            &std::env::var("REPO").unwrap_or_default(),
            &std::env::var("CHECKOUT").unwrap_or_default(),
        )
    };

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(run_dagger_flow(&params))
}

fn required_env(key: &str) -> eyre::Result<String> {
    std::env::var(key).map_err(|_| eyre::eyre!("missing env {key}"))
}