//! GraphQL `/graphql/v2` mounting (HTTP + `graphql-transport-ws`).

use async_graphql::dynamic::Schema;
use async_graphql_poem::{GraphQL, GraphQLSubscription};
use poem::middleware::Middleware;
use poem::{Endpoint, EndpointExt, IntoResponse, Request, Response, Result, Route, post};

use crate::auth;

pub type WarpSchema = Schema;

#[derive(Clone, Default)]
pub struct GraphQLAuth;

impl<E> Middleware<E> for GraphQLAuth
where
    E: Endpoint<Output = Response>,
{
    type Output = GraphQLAuthEndpoint<E>;

    fn transform(&self, ep: E) -> Self::Output {
        GraphQLAuthEndpoint { inner: ep }
    }
}

pub struct GraphQLAuthEndpoint<E> {
    inner: E,
}

impl<E> Endpoint for GraphQLAuthEndpoint<E>
where
    E: Endpoint<Output = Response>,
{
    type Output = Response;

    async fn call(&self, req: Request) -> Result<Self::Output> {
        if !auth::authorized(req.headers()) {
            let op = req.uri().query().and_then(|q| {
                q.split('&')
                    .find_map(|p| p.strip_prefix("op=").map(str::to_string))
            });
            auth::log_request(
                req.method().as_str(),
                req.uri().path(),
                op.as_deref().unwrap_or(""),
                req.headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok()),
                401,
            );
            return Ok(poem::http::StatusCode::UNAUTHORIZED.into_response());
        }
        self.inner.call(req).await
    }
}

pub fn mount(schema: Schema) -> Route {
    let sub = GraphQLSubscription::new(schema.clone());
    let gql = post(GraphQL::new(schema)).get(sub);
    Route::new().at("/graphql/v2", gql.with(GraphQLAuth))
}