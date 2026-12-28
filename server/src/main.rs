//! Single process: `warp-core` (8081 + 8082) + `warp-gateway` (8080).

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let core_http: u16 = std::env::var("CORE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8081);
    let ws_port: u16 = std::env::var("WARP_WS_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8082);
    let gateway_port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    if std::env::var("CORE_URL").is_err() && std::env::var("MOJO_URL").is_err() {
        unsafe {
            std::env::set_var("CORE_URL", format!("http://127.0.0.1:{core_http}"));
        }
    }

    tokio::spawn(async move {
        if let Err(e) = warp_core::run_servers(core_http, ws_port).await {
            tracing::error!("warp-core exited: {e}");
        }
    });

    // Give core a moment to bind.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    let addr = format!("0.0.0.0:{gateway_port}");
    tracing::info!(%addr, "warp-gateway listening");
    poem::Server::new(poem::listener::TcpListener::bind(addr))
        .run(warp_gateway::build_app_with_tracing())
        .await
}