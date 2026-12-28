//! Parity tests ported from Python `test_gateway.py`.

use std::time::Duration;

use futures_util::StreamExt;
use poem::http::StatusCode;
use poem::test::TestClient;
use reqwest::Client;
use serde_json::json;

use crate::build_app;
use crate::overrides::OverrideContext;
use crate::proxy::with_repo;
use crate::schema_build::build_warp_schema;
use crate::test_support::viewer_input;

const GET_USER: &str = r#"query GetUser($requestContext: RequestContext!) {
  user(requestContext: $requestContext) {
    ... on UserOutput {
      apiKeyOwnerType principalType
      user {
        profile { uid }
        llms { agentMode { defaultId } }
      }
    }
  }
}"#;

fn setup_token() {
    unsafe {
        std::env::set_var("WARP_SERVER_TOKEN", "t0ken");
    }
}

async fn as_json(r: poem::test::TestResponse) -> serde_json::Value {
    serde_json::to_value(r.json().await).expect("json body")
}

#[tokio::test]
async fn requires_bearer() {
    setup_token();
    let cli = TestClient::new(build_app());
    let body = json!({"query": GET_USER, "variables": {"requestContext": {"clientContext": {}, "osContext": {}}}});
    let r = cli.post("/graphql/v2?op=GetUser").body_json(&body).send().await;
    r.assert_status(StatusCode::UNAUTHORIZED);
    let r = cli
        .post("/graphql/v2?op=GetUser")
        .header("Authorization", "Bearer nope")
        .body_json(&body)
        .send()
        .await;
    r.assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn get_user_matches_client_query() {
    setup_token();
    let cli = TestClient::new(build_app());
    let body = json!({"query": GET_USER, "variables": {"requestContext": {"clientContext": {}, "osContext": {}}}});
    let r = cli
        .post("/graphql/v2?op=GetUser")
        .header("Authorization", "Bearer t0ken")
        .body_json(&body)
        .send()
        .await;
    r.assert_status(StatusCode::OK);
    let json = as_json(r).await;
    assert!(json.get("errors").is_none(), "{json}");
    let user = &json["data"]["user"];
    assert_eq!(user["principalType"], "USER");
    assert_eq!(user["user"]["profile"]["uid"], "owner");
    assert_eq!(user["user"]["llms"]["agentMode"]["defaultId"], "rwx-claude");
}

#[tokio::test]
async fn accepts_wk_prefixed_key() {
    setup_token();
    let cli = TestClient::new(build_app());
    let body = json!({"query": GET_USER, "variables": {"requestContext": {"clientContext": {}, "osContext": {}}}});
    let r = cli
        .post("/graphql/v2?op=GetUser")
        .header("Authorization", "Bearer wk-t0ken")
        .body_json(&body)
        .send()
        .await;
    r.assert_status(StatusCode::OK);
    let json = as_json(r).await;
    assert!(json.get("errors").is_none(), "{json}");
}

#[test]
fn with_repo_injects_environment() {
    unsafe {
        std::env::set_var("WARP_ENVIRONMENTS", "web=o/web");
    }
    let uid = crate::environments::uid_for_name("web");
    let body = format!(r#"{{"config":{{"environment_id":"{uid}"}}}}"#).into_bytes();
    let out = with_repo("/api/v1/agent/run", body);
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["repo"], "https://github.com/o/web.git");
    let body = b"{}".to_vec();
    assert_eq!(with_repo("/api/v1/agent/runs/1", body.clone()), body);
}

#[test]
fn updated_cloud_objects_serves_environments() {
    unsafe {
        std::env::set_var("WARP_ENVIRONMENTS", "web=o/web");
    }
    let v = crate::overrides::updated_cloud_objects_for_test().expect("value");
    let data = serde_json::to_value(v).expect("json");
    let objects = data["genericStringObjects"].as_array().expect("objects");
    let o = objects
        .iter()
        .find(|v| v["format"] == "JsonCloudEnvironment")
        .expect("JsonCloudEnvironment object");
    let model: serde_json::Value =
        serde_json::from_str(o["serializedModel"].as_str().expect("serializedModel")).unwrap();
    assert_eq!(model["github_repos"][0]["repo"], "web");
}

#[tokio::test]
async fn subscription_pushes_run_changes() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/runs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "runs": [{"run_id": "r1", "state": "QUEUED", "artifacts": []}],
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/runs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "runs": [{"run_id": "r1", "state": "INPROGRESS", "artifacts": []}],
        })))
        .mount(&server)
        .await;
    let mojo = server.uri();
    let overrides = OverrideContext::new(Client::new(), mojo, String::new());
    let mut stream = overrides
        .subscription_stream("RootSubscription.warpDriveUpdates")
        .await
        .expect("stream");
    let item = tokio::time::timeout(Duration::from_secs(10), stream.next())
        .await
        .expect("timeout")
        .expect("item")
        .expect("ok");
    let v = serde_json::to_value(item).unwrap();
    assert_eq!(v["taskId"], "r1");
}

#[tokio::test]
async fn mojo_runs_reads_mock_server() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/runs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "runs": [{"run_id": "run-1", "title": "t", "state": "QUEUED"}],
        })))
        .mount(&server)
        .await;
    let ctx = std::sync::Arc::new(OverrideContext::new(
        Client::new(),
        server.uri(),
        String::new(),
    ));
    let runs = crate::overrides::core_runs_for_test(&ctx).await.expect("runs");
    assert_eq!(runs[0].run_id, "run-1");
}

#[tokio::test]
async fn list_ai_override_value_has_run_ids() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/runs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "runs": [
                {"run_id": "run-1", "title": "Add a line", "prompt": "Add a line", "state": "SUCCEEDED"},
                {"run_id": "run-2", "title": "", "prompt": "Fix the thing", "state": "INPROGRESS"},
            ]
        })))
        .mount(&server)
        .await;
    let ctx = std::sync::Arc::new(OverrideContext::new(
        Client::new(),
        server.uri(),
        String::new(),
    ));
    let v = crate::overrides::list_ai_for_test(&ctx)
        .await
        .expect("value");
    let data = serde_json::to_value(&v).expect("json");
    let convs = data["conversations"].as_array().expect("conversations");
    assert_eq!(convs[0]["conversationId"], "run-1");
}

#[tokio::test]
async fn list_ai_conversations_http_returns_ok() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    setup_token();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/runs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"runs": []})))
        .mount(&server)
        .await;
    unsafe {
        std::env::set_var("CORE_URL", server.uri());
        std::env::set_var("MOJO_URL", server.uri());
    }
    let q = "{ listAIConversations(input:{}, requestContext:{clientContext:{}, osContext:{}}) { __typename ... on ListAIConversationsOutput { conversations { conversationId } } } }";
    let r = TestClient::new(build_app())
        .post("/graphql/v2")
        .header("Authorization", "Bearer t0ken")
        .body_json(&json!({"query": q}))
        .send()
        .await;
    r.assert_status(StatusCode::OK);
    let data = as_json(r).await;
    assert!(data.get("errors").is_none(), "{data}");
}

#[tokio::test]
async fn messages_over_http() {
    setup_token();
    unsafe {
        std::env::remove_var("WARP_DATA_DIR");
    }
    let cli = TestClient::new(build_app());
    let h = "Bearer t0ken";
    let r = cli
        .post("/api/v1/agent/messages")
        .header("Authorization", h)
        .body_json(&json!({
            "to": ["rx"],
            "subject": "s",
            "body": "b",
            "sender_run_id": "ry",
        }))
        .send()
        .await;
    r.assert_status(StatusCode::OK);
    let sent = as_json(r).await;
    let mid = sent["message_ids"][0].as_str().unwrap().to_string();
    let list = as_json(
        cli.get("/api/v1/agent/messages/rx")
            .header("Authorization", h)
            .send()
            .await,
    )
    .await;
    assert_eq!(list[0]["message_id"], mid);
    let pending = as_json(
        cli.get("/api/v1/harness-support/pending-inputs")
            .header("Authorization", h)
            .header("x-warp-cloud-agent-id", "rx")
            .send()
            .await,
    )
    .await;
    assert_eq!(pending["items"][0]["id"], mid);
    let read = as_json(
        cli.post(format!("/api/v1/agent/messages/{mid}/read"))
            .header("Authorization", h)
            .send()
            .await,
    )
    .await;
    assert_eq!(read["body"], "b");
    let denied = cli
        .get("/api/v1/agent/messages/rx")
        .header("Authorization", "no")
        .send()
        .await;
    denied.assert_status(StatusCode::UNAUTHORIZED);
}

#[test]
fn viewer_input_extraction() {
    assert_eq!(
        viewer_input(r#"{"ExecuteCommand": {"buffer_id": "b", "command": "ls -la"}}"#),
        Some((
            "viewer command".into(),
            "ls -la".into(),
            None
        ))
    );
    assert_eq!(
        viewer_input(r#"{"SendAgentPrompt": {"id": "req-1", "prompt": "do x"}}"#),
        Some(("viewer prompt".into(), "do x".into(), Some("req-1".into())))
    );
    assert_eq!(
        viewer_input(r#"{"WriteToPty": {"request_id": "r", "bytes": [104, 105, 10]}}"#),
        Some(("viewer pty input".into(), "hi\n".into(), None))
    );
    assert!(viewer_input(r#"{"Initialize": {"viewer_id": null}}"#).is_none());
    assert!(viewer_input(r#"{"Ping": {"data": [1]}}"#).is_none());
    assert!(viewer_input("not json").is_none());
}