//! Warp cloud agent API core (Rust port of mojo-warp-server).

pub mod dispatch;
pub mod http;
pub mod jsonlite;
pub mod router;
pub mod runs;
pub mod runs_pg;
pub mod session;

pub use dispatch::{dispatcher_from_env, Dispatcher, RecordingDispatcher, RwxDispatcher};
pub use http::authorized;
pub use router::{route, Reply};
pub use runs::RunStore;
pub use session::{session_router, SharedStore};

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::sync::Mutex;

/// Shared runtime state for HTTP API and session server.
pub struct ServerState {
    pub store: SharedStore,
    pub dispatcher: Arc<Mutex<Box<dyn Dispatcher + Send>>>,
    pub token: String,
}

impl ServerState {
    pub fn new(store: SharedStore, dispatcher: Box<dyn Dispatcher + Send>, token: String) -> Arc<Self> {
        Arc::new(Self {
            store,
            dispatcher: Arc::new(Mutex::new(dispatcher)),
            token,
        })
    }

    pub fn from_env() -> Arc<Self> {
        let store = Arc::new(Mutex::new(RunStore::from_env()));
        let dispatcher = dispatcher_from_env();
        let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
        Self::new(store, dispatcher, token)
    }

    pub async fn from_env_embedded(
        pool: sqlx::PgPool,
        checkpoint: runs_pg::RunCheckpoint,
        dispatcher: Box<dyn Dispatcher + Send>,
    ) -> Arc<Self> {
        let store = Arc::new(Mutex::new(
            RunStore::from_postgres(pool, checkpoint).await,
        ));
        let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
        Self::new(store, dispatcher, token)
    }
}

/// Run HTTP API (`PORT` or `http_port`) and session WebSocket (`WARP_WS_PORT` or `ws_port`).
pub async fn run_servers(
    http_port: u16,
    ws_port: u16,
    embedded: Option<(sqlx::PgPool, runs_pg::RunCheckpoint, Box<dyn Dispatcher + Send>)>,
) -> Result<(), std::io::Error> {
    let state = if let Some((pool, checkpoint, dispatcher)) = embedded {
        ServerState::from_env_embedded(pool, checkpoint, dispatcher).await
    } else if let Ok(url) = std::env::var("WARP_DATABASE_URL") {
        let pool = sqlx::PgPool::connect(&url)
            .await
            .map_err(std::io::Error::other)?;
        warp_embedded_schema(&pool).await.map_err(std::io::Error::other)?;
        ServerState::from_env_embedded(pool, Arc::new(|_, _| {}), dispatcher_from_env()).await
    } else {
        ServerState::from_env()
    };
    if state.token.is_empty() {
        tracing::warn!("WARP_SERVER_TOKEN is not set — API auth disabled");
    }
    let http_app = http::http_router(state.clone());
    let ws_app = session_router(state.store.clone());

    let http_addr = SocketAddr::from(([0, 0, 0, 0], http_port));
    let ws_addr = SocketAddr::from(([0, 0, 0, 0], ws_port));

    tracing::info!(%http_addr, "warp-core HTTP listening");
    tracing::info!(%ws_addr, "warp-core session WS listening");

    let http = async {
        let listener = tokio::net::TcpListener::bind(http_addr).await?;
        axum::serve(listener, http_app).await
    };
    let ws = async {
        let listener = tokio::net::TcpListener::bind(ws_addr).await?;
        axum::serve(listener, ws_app).await
    };
    tokio::try_join!(http, ws)?;
    Ok(())
}

async fn warp_embedded_schema(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(
        "CREATE TABLE IF NOT EXISTS warp_agent_runs (
            run_id TEXT PRIMARY KEY,
            title TEXT NOT NULL DEFAULT '',
            prompt TEXT NOT NULL DEFAULT '',
            state TEXT NOT NULL DEFAULT 'QUEUED',
            summary TEXT NOT NULL DEFAULT '',
            parent TEXT NOT NULL DEFAULT '',
            repo TEXT NOT NULL DEFAULT '',
            session_link TEXT NOT NULL DEFAULT '',
            artifacts JSONB NOT NULL DEFAULT '[]'::jsonb,
            term JSONB NOT NULL DEFAULT '[]'::jsonb
        )",
    ))
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod router_tests {
    use super::*;
    use crate::dispatch::RecordingDispatcher;

    fn finish_flow(store: &mut RunStore, d: &mut RecordingDispatcher, run_id: &str) {
        let _ = route(
            store,
            d,
            "POST",
            "/api/v1/harness-support/notify-user",
            r#"{"message":"m"}"#,
            run_id,
        );
        let _ = route(
            store,
            d,
            "POST",
            "/api/v1/harness-support/finish-task",
            r#"{"success":true,"summary":"done"}"#,
            run_id,
        );
        let _ = route(
            store,
            d,
            "POST",
            "/api/v1/harness-support/report-shutdown",
            "{}",
            run_id,
        );
    }

    #[test]
    fn create_and_get() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let r = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"fix \"it\""}"#,
            "",
        );
        assert_eq!(r.status, 200);
        assert!(r.body.contains("\"run_id\":\"run-1\""));
        let g = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert_eq!(g.status, 200);
        assert!(g.body.contains("\"state\":\"QUEUED\""));
        assert!(g.body.contains(r#""prompt":"fix \"it\"""#));
    }

    #[test]
    fn finish_task_sets_state() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/notify-user",
            r#"{"message":"m"}"#,
            "run-1",
        );
        let mid = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(mid.body.contains("\"state\":\"INPROGRESS\""));
        finish_flow(&mut store, &mut d, "run-1");
        let end = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(end.body.contains("\"state\":\"SUCCEEDED\""));
        assert!(end.body.contains("\"message\":\"done\""));
    }

    #[test]
    fn failed_dispatch_fails_run() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(false);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r.body.contains("\"state\":\"FAILED\""));
    }

    #[test]
    fn list_runs_newest_first() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"first"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"second"}"#,
            "",
        );
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs?limit=10",
            "",
            "",
        );
        assert_eq!(r.status, 200);
        let p2 = r.body.find("\"prompt\":\"second\"").unwrap();
        let p1 = r.body.find("\"prompt\":\"first\"").unwrap();
        assert!(p2 < p1);
    }

    #[test]
    fn rwx_argv_has_prompt_literal() {
        let d = RwxDispatcher::new(
            "agent-run",
            "https://github.com/o/r.git",
            "main",
            "claude",
            "https://srv",
        );
        let a = d.argv("run-1", "x; rm -rf /", "t", "", "");
        assert!(a.contains(&"prompt=x; rm -rf /".to_string()));
        assert!(a.iter().any(|p| p == "flow=dagger"));
        assert_eq!(a[0], "rwx");
    }

    #[test]
    fn cancel_stops_run() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/notify-user",
            r#"{"session_link":"https://cloud.rwx.com/o/runs/abc123"}"#,
            "run-1",
        );
        let r = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/tasks/run-1/cancel",
            "",
            "",
        );
        assert_eq!(r.status, 200);
        assert_eq!(d.cancelled[0], "abc123");
        let g = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(g.body.contains("\"state\":\"CANCELLED\""));
    }

    #[test]
    fn persistence_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let id = {
            let mut a = RunStore::with_options(true, Some(path.clone()));
            let id = a.create("line1\nline2", "t", "", "");
            a.add_terminal(&id, "out\n▶ x");
            a.finish(&id, true, "done");
            id
        };
        let b = RunStore::with_options(true, Some(path));
        assert_eq!(b.runs.len(), 1);
        assert_eq!(b.runs[0].prompt, "line1\nline2");
        assert_eq!(b.runs[0].state, runs::SUCCEEDED);
        assert_eq!(b.runs[0].term[0], "out\n▶ x");
        assert!(!id.is_empty());
    }

    #[test]
    fn error_shutdown_fails_run() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/report-shutdown",
            r#"{"error":{"category":"c","message":"boom"}}"#,
            "run-1",
        );
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r.body.contains("\"state\":\"FAILED\""));
    }

    #[test]
    fn pull_request_artifact() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let pr = r#"{"artifact_type":"PULL_REQUEST","data":{"url":"https://github.com/o/r/pull/1","branch":"agent/run-1"}}"#;
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/report-artifact",
            pr,
            "run-1",
        );
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r.body.contains(pr));
    }

    #[test]
    fn uuid_run_ids() {
        let mut store = RunStore::with_options(true, None);
        let a = store.create("x", "x", "", "");
        let b = store.create("x", "x", "", "");
        assert_eq!(a.len(), 36);
        assert_ne!(a, b);
        assert_eq!(&a[8..9], "-");
        assert_eq!(&a[14..15], "4");
    }

    #[test]
    fn unknown_run_404() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        assert_eq!(
            route(
                &mut store,
                &mut d,
                "GET",
                "/api/v1/agent/runs/nope",
                "",
                "",
            )
            .status,
            404
        );
        assert_eq!(
            route(&mut store, &mut d, "GET", "/other", "", "").status,
            404
        );
    }

    #[test]
    fn run_is_dispatched() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        assert_eq!(d.dispatched.len(), 1);
        assert_eq!(d.dispatched[0], "run-1");
    }

    #[test]
    fn repo_override_in_argv() {
        let d = RwxDispatcher::new(
            "agent-run",
            "https://github.com/o/r.git",
            "main",
            "claude",
            "https://srv",
        );
        let joined = d
            .argv("run-1", "p", "t", "https://github.com/x/y.git", "")
            .join("|");
        assert!(joined.contains("repo=https://github.com/x/y.git|"));
        assert!(!joined.contains("repo=https://github.com/o/r.git|"));
    }

    #[test]
    fn followup_requeues_finished_run() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        assert_eq!(
            route(
                &mut store,
                &mut d,
                "POST",
                "/api/v1/agent/runs/run-1/followups",
                r#"{"message":"more"}"#,
                "",
            )
            .status,
            409
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/finish-task",
            r#"{"success":true,"summary":"done"}"#,
            "run-1",
        );
        assert_eq!(
            route(
                &mut store,
                &mut d,
                "POST",
                "/api/v1/agent/runs/run-1/followups",
                r#"{"message":"more"}"#,
                "",
            )
            .status,
            200
        );
        assert_eq!(d.dispatched.len(), 2);
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r.body.contains("\"state\":\"QUEUED\""));
    }

    #[test]
    fn child_runs_linked() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"parent"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"kid","parent_run_id":"run-1"}"#,
            "",
        );
        let p = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(p.body.contains("\"children\":[\"run-2\"]"));
        let c = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-2",
            "",
            "",
        );
        assert!(c.body.contains("\"parent_run_id\":\"run-1\""));
    }

    #[test]
    fn terminal_output_sets_session_id() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let r0 = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r0.body.contains("\"session_id\":null"));
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/terminal-output",
            r#"{"text":"hi\nthere"}"#,
            "run-1",
        );
        assert_eq!(store.runs[0].term[0], "hi\nthere");
        let r1 = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r1.body.contains("\"session_id\":\"run-1\""));
    }

    #[test]
    fn cancel_immune_to_late_finish() {
        let mut store = RunStore::new();
        let mut d = RecordingDispatcher::new(true);
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/run",
            r#"{"prompt":"x"}"#,
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/notify-user",
            r#"{"session_link":"https://cloud.rwx.com/o/runs/x"}"#,
            "run-1",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/agent/tasks/run-1/cancel",
            "",
            "",
        );
        let _ = route(
            &mut store,
            &mut d,
            "POST",
            "/api/v1/harness-support/finish-task",
            r#"{"success":true}"#,
            "run-1",
        );
        let r = route(
            &mut store,
            &mut d,
            "GET",
            "/api/v1/agent/runs/run-1",
            "",
            "",
        );
        assert!(r.body.contains("\"state\":\"CANCELLED\""));
    }
}