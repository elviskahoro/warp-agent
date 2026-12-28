//! `warp-gateway` binary entrypoint.

use poem::listener::TcpListener;
use poem::Server;
use warp_gateway::{build_app_with_tracing, listen_addr};

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let addr = listen_addr();
    tracing::info!(%addr, "warp-gateway listening");
    Server::new(TcpListener::bind(addr))
        .run(build_app_with_tracing())
        .await
}