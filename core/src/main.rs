//! `warp-core` — Rust agent API (replaces mojo-warp-server).

use warp_core::run_servers;

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let http_port = std::env::var("CORE_PORT")
        .or_else(|_| std::env::var("PORT"))
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8081);
    let ws_port = std::env::var("WARP_WS_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8082);

    run_servers(http_port, ws_port, None).await
}