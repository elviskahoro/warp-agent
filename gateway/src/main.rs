//! Warp gateway: Poem HTTP front (GraphQL + REST proxy). See `docs/rust-graphql-framework-choice.md`.

mod graphql;

use poem::{get, handler, listener::TcpListener, middleware::Tracing, EndpointExt, Route, Server};

// Wired in `graphql` module; mounted on `/graphql/v2` in a follow-up.
#[expect(unused_imports)]
use graphql::{GraphQL, GraphQLSubscription};

#[handler]
fn health() -> &'static str {
    "ok"
}

#[handler]
fn ready() -> &'static str {
    // GraphQL schema build lands in a follow-up (#141).
    "warp-gateway scaffold"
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

    let app = Route::new()
        .at("/health", get(health))
        .at("/ready", get(ready))
        // TODO(#141): POST+WS `/graphql/v2` via async_graphql_poem, bearer auth, overrides.
        // TODO(#141): REST proxy, SSE, messages, `/sessions/join/:run_id` relay.
        .with(Tracing);

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    Server::new(TcpListener::bind(addr)).run(app).await
}