//! Single process: embedded tursopg + DBOS + `warp-core` + `warp-gateway`.

use std::sync::Arc;

mod embedded_stack;
mod local_dispatch;

use warp_core::dispatch::{dispatcher_from_env, Dispatcher};
use warp_core::runs_pg::RunCheckpoint;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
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

    let data_dir = std::env::var("WARP_DATA_DIR").unwrap_or_else(|_| ".warp-data".into());
    tracing::info!(%data_dir, "starting embedded tursopg + DBOS");
    let embedded = Arc::new(embedded_stack::EmbeddedStack::start(&data_dir).await?);
    unsafe {
        std::env::set_var("WARP_DATABASE_URL", embedded.database_url());
    }

    if std::env::var("CORE_URL").is_err() && std::env::var("MOJO_URL").is_err() {
        unsafe {
            std::env::set_var("CORE_URL", format!("http://127.0.0.1:{core_http}"));
        }
    }

    let dispatch_mode = std::env::var("WARP_DISPATCH_MODE").unwrap_or_else(|_| "embedded".into());
    let dispatcher: Box<dyn Dispatcher + Send> = match dispatch_mode.to_lowercase().as_str() {
        "rwx" | "cloud" => dispatcher_from_env(),
        _ => Box::new(local_dispatch::LocalDispatcher::new(
            embedded.agent_dispatch.clone(),
        )),
    };

    let checkpoint: RunCheckpoint = {
        let emb = embedded.clone();
        Arc::new(move |run_id: &str, state: &str| {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let emb = emb.clone();
                let run_id = run_id.to_owned();
                let state = state.to_owned();
                handle.spawn(async move {
                    if let Err(e) = emb.checkpoint_run(&run_id, &state).await {
                        tracing::warn!("dbos checkpoint failed: {e}");
                    }
                });
            }
        })
    };

    let pool = embedded.pool.clone();
    tokio::spawn(async move {
        if let Err(e) = warp_core::run_servers(
            core_http,
            ws_port,
            Some((pool, checkpoint, dispatcher)),
        )
        .await
        {
            tracing::error!("warp-core exited: {e}");
        }
    });

    tokio::time::sleep(std::time::Duration::from_millis(400)).await;

    let addr = format!("0.0.0.0:{gateway_port}");
    tracing::info!(%addr, "warp-gateway listening (embedded stack)");
    poem::Server::new(poem::listener::TcpListener::bind(addr))
        .run(warp_gateway::build_app_with_tracing())
        .await?;

    Ok(())
}