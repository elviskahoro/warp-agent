//! Reverse proxy to the Mojo core and `environment_id` → `repo` on `agent/run`.

use poem::http::StatusCode;
use poem::{Endpoint, Request, Response, Result};
use reqwest::Client;

use crate::auth;
use crate::environments;

#[derive(Clone)]
pub struct ProxyState {
    pub client: Client,
    pub mojo_url: String,
}

#[derive(Clone)]
pub struct ApiProxy(pub ProxyState);

impl Endpoint for ApiProxy {
    type Output = Response;

    async fn call(&self, req: Request) -> Result<Self::Output> {
        if !auth::authorized(req.headers()) {
            auth::log_request(
                req.method().as_str(),
                req.uri().path(),
                "",
                req.headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok()),
                401,
            );
            return Ok(Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .body(poem::Body::from(
                    serde_json::json!({"error": "unauthorized"}).to_string(),
                )));
        }

        let method = req.method().clone();
        let uri = req.uri().clone();
        let path = uri.path().to_string();
        let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
        let url = format!(
            "{}{}{}",
            self.0.mojo_url.trim_end_matches('/'),
            path,
            query
        );

        let auth_hdr = req
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let header_pairs: Vec<(String, String)> = req
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                let n = name.as_str();
                if matches!(
                    n.to_lowercase().as_str(),
                    "host" | "content-length" | "connection" | "transfer-encoding"
                ) {
                    return None;
                }
                value.to_str().ok().map(|v| (n.to_string(), v.to_string()))
            })
            .collect();

        let body = req.into_body().into_vec().await?;
        let body = with_repo(&path, body);

        let mut upstream = self.0.client.request(method.clone(), url).body(body);
        for (n, v) in header_pairs {
            upstream = upstream.header(n, v);
        }

        let resp = upstream.send().await.map_err(|e| {
            poem::Error::from_string(e.to_string(), poem::http::StatusCode::BAD_GATEWAY)
        })?;

        let status = resp.status();
        let status = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        let mut builder = Response::builder().status(status);
        for (name, value) in resp.headers() {
            let n = name.as_str();
            if matches!(
                n.to_lowercase().as_str(),
                "host" | "content-length" | "connection" | "transfer-encoding"
            ) {
                continue;
            }
            if let Ok(v) = value.to_str() {
                builder = builder.header(n, v);
            }
        }
        let body = resp.bytes().await.map_err(|e| {
            poem::Error::from_string(e.to_string(), poem::http::StatusCode::BAD_GATEWAY)
        })?;
        auth::log_request(
            method.as_str(),
            &path,
            "",
            auth_hdr.as_deref(),
            status.as_u16(),
        );
        Ok(builder.body(body))
    }
}

pub fn with_repo(path: &str, body: Vec<u8>) -> Vec<u8> {
    if !path.ends_with("/agent/run") {
        return body;
    }
    let Ok(mut data) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return body;
    };
    let env_id = data
        .get("config")
        .and_then(|c| c.get("environment_id"))
        .and_then(|v| v.as_str());
    if let Some(env_id) = env_id {
        if let Some(url) = environments::clone_url(env_id) {
            data["repo"] = serde_json::Value::String(url);
            if let Ok(out) = serde_json::to_vec(&data) {
                return out;
            }
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_repo_from_environment() {
        unsafe {
            std::env::set_var("WARP_ENVIRONMENTS", "web=o/web");
        }
        let uid = environments::uid_for_name("web");
        let body = format!(r#"{{"config":{{"environment_id":"{uid}"}}}}"#).into_bytes();
        let out = with_repo("/api/v1/agent/run", body);
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["repo"], "https://github.com/o/web.git");
    }
}