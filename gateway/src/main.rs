//! Warp gateway: Poem HTTP front (GraphQL + REST proxy). See `docs/rust-graphql-framework-choice.md`.

mod api;
mod auth;
mod environments;
mod events;
mod graphql;
mod messages;
mod overrides;
mod proxy;
mod schema_build;
mod sessions;
mod state;

use poem::listener::TcpListener;
use poem::middleware::Tracing;
use poem::{get, handler, post, EndpointExt, Route, Server};
use reqwest::Client;

use proxy::ProxyState;
use schema_build::build_warp_schema;
use state::GatewayState;

#[handler]
fn health() -> &'static str {
    "ok"
}

#[handler]
fn ready() -> &'static str {
    "ok"
}

fn listen_addr() -> String {
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    format!("0.0.0.0:{port}")
}

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let http = Client::new();
    let mojo_url = std::env::var("MOJO_URL").unwrap_or_else(|_| "http://127.0.0.1:8081".into());
    let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
    let overrides = overrides::OverrideContext::new(http.clone(), mojo_url.clone(), token);
    let schema = build_warp_schema(overrides).expect("build GraphQL schema");
    let proxy = ProxyState {
        client: http,
        mojo_url,
    };
    let events = events::EventLog::new(proxy.clone());
    let state = GatewayState {
        proxy: proxy.clone(),
        messages: messages::MessageStore::open(),
        events,
    };

    let app = Route::new()
        .at("/health", get(health))
        .at("/ready", get(ready))
        .nest("/", graphql::mount(schema))
        .at("/api/v1/agent/messages", post(api::messages_send))
        .at(
            "/api/v1/agent/messages/:message_id/:action",
            post(api::messages_mark),
        )
        .at("/api/v1/agent/messages/:run_id", get(api::messages_list))
        .at(
            "/api/v1/harness-support/pending-inputs",
            get(api::pending_inputs),
        )
        .at(
            "/api/v1/harness-support/inputs/delivered",
            post(api::inputs_delivered),
        )
        .at("/api/v1/agent/events/stream", get(api::event_stream))
        .at(
            "/sessions/join/*path",
            get(sessions::relay_session),
        )
        .at("/api/v1/*path", proxy::ApiProxy(proxy))
        .data(state)
        .with(Tracing);

    let addr = listen_addr();
    tracing::info!(%addr, "warp-gateway listening");
    Server::new(TcpListener::bind(addr)).run(app).await
}