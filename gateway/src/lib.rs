//! Warp gateway library (Poem + async-graphql). See `docs/rust-graphql-framework-choice.md`.

pub mod api;
pub mod auth;
mod drive_store;
pub mod environments;
pub mod events;
pub mod graphql;
pub mod graphql_embedded;
pub mod graphql_fixtures;
pub mod graphql_queries;
pub mod llm_provider;
pub mod local_mutations;
#[cfg(test)]
mod graphql_smoke;
pub mod messages;
pub mod overrides;
pub mod proxy;
pub mod schema_build;
pub mod sdl_defaults;
pub mod sessions;
pub mod state;

use poem::{get, handler, post, EndpointExt, Route};
use reqwest::Client;

use proxy::ProxyState;
use schema_build::build_warp_schema;
use state::GatewayState;

#[cfg(test)]
mod gateway_tests;

/// Test-only hooks for parity tests (Python `test_gateway.py`).
#[doc(hidden)]
pub mod test_support {
    pub use crate::events::EventLog;
    pub use crate::messages::MessageStore;
    pub use crate::sessions::viewer_input;
}

#[handler]
fn health() -> &'static str {
    "ok"
}

#[handler]
fn ready() -> &'static str {
    "ok"
}

/// Build the full Poem route table (GraphQL, REST side routes, warp-core proxy).
pub fn build_app() -> impl poem::IntoEndpoint {
    let http = Client::new();
    let core_url = std::env::var("CORE_URL")
        .or_else(|_| std::env::var("MOJO_URL"))
        .unwrap_or_else(|_| "http://127.0.0.1:8081".into());
    let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
    let overrides = overrides::OverrideContext::new(http.clone(), core_url.clone(), token);
    let schema = build_warp_schema(overrides).expect("build GraphQL schema");
    let proxy = ProxyState {
        client: http,
        core_url,
    };
    let events = events::EventLog::new(proxy.clone());
    let state = GatewayState {
        proxy: proxy.clone(),
        messages: messages::MessageStore::open(),
        events,
    };

    Route::new()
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
        .at("/sessions/join/*path", get(sessions::relay_session))
        .at("/api/v1/*path", proxy::ApiProxy(proxy))
        .data(state)
}

/// Like [`build_app`] but with request tracing middleware (production binary).
pub fn build_app_with_tracing() -> impl poem::Endpoint {
    use poem::middleware::Tracing;
    build_app().with(Tracing)
}

pub fn listen_addr() -> String {
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    format!("0.0.0.0:{port}")
}