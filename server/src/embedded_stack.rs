//! Embedded Turso (tursopg) + DBOS for the all-in-one `warp-server` process.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

use dbos::sysdb::postgres::{Config as SysdbConfig, PostgresSystemDatabase};
use dbos::{Config, DBOS, EngineOnly, Result as DbosResult, StartOptions, WorkflowRef};
use warp_dispatch_flow::AgentRunParams;
use sqlx::{AssertSqlSafe, PgPool};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use turso_core::{ConnectOpts, SessionRole};
use turso_pg_server::TursoPgServer;

const APP_VERSION: &str = "1.0.0";
const DBOS_APP_ID: &str = "warp-agent";

/// Live embedded database + launched DBOS runtime.
pub struct EmbeddedStack {
    database_url: String,
    pub pool: PgPool,
    #[allow(dead_code)]
    pub dbos: Arc<DBOS>,
    run_checkpoint: WorkflowRef<(String, String), (), EngineOnly>,
    pub agent_dispatch: WorkflowRef<AgentRunParams, (), EngineOnly>,
    _serve: JoinHandle<()>,
    _data_dir: PathBuf,
}

impl EmbeddedStack {
    pub async fn start(data_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        let db_file = data_dir.join("embedded.db");
        let db_file_s = db_file.to_string_lossy().to_string();

        let (_io, db) = turso_pg::open_database(
            &db_file_s,
            None,
            turso_pg::OpenFlags::default(),
            turso_pg::DatabaseOpts::new(),
        )?;
        let server = TursoPgServer::new(
            "127.0.0.1:0".to_string(),
            db_file_s,
            db,
            ConnectOpts::new(SessionRole::Superuser),
            Arc::new(AtomicUsize::new(0)),
        );

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let serve = tokio::spawn(async move {
            if let Err(e) = server.serve(listener).await {
                tracing::error!("embedded tursopg serve ended: {e}");
            }
        });

        let database_url =
            format!("postgresql://postgres@127.0.0.1:{port}/main?sslmode=disable");

        let sysdb = SysdbConfig {
            max_connections: 8,
            ..SysdbConfig::new(&database_url)
        };
        PostgresSystemDatabase::connect(&sysdb).await?;

        let pool = PgPool::connect(&database_url).await?;
        migrate_warp_agent_schema(&pool).await?;

        let config = Config {
            app_version: Some(APP_VERSION.to_owned()),
            ..Config::new(DBOS_APP_ID, database_url.clone())
        };
        let dbos = Arc::new(DBOS::new(config));
        let run_checkpoint = dbos.register_workflow("warp_run_checkpoint", checkpoint_workflow)?;
        let agent_dispatch =
            crate::local_dispatch::register_agent_dagger_workflow(&dbos)?;
        dbos.launch().await?;

        Ok(Self {
            database_url,
            pool,
            dbos,
            run_checkpoint,
            agent_dispatch,
            _serve: serve,
            _data_dir: data_dir,
        })
    }

    pub fn database_url(&self) -> &str {
        &self.database_url
    }

    pub async fn checkpoint_run(&self, run_id: &str, state: &str) -> anyhow::Result<()> {
        self.run_checkpoint
            .start_with(
                (run_id.to_owned(), state.to_owned()),
                StartOptions::default(),
            )
            .await
            .map_err(|e| anyhow::anyhow!("checkpoint start: {e}"))?
            .result()
            .await
            .map_err(|e| anyhow::anyhow!("checkpoint result: {e}"))?;
        Ok(())
    }
}

async fn checkpoint_workflow((run_id, state): (String, String)) -> DbosResult<()> {
    tracing::debug!(%run_id, %state, "dbos run checkpoint");
    Ok(())
}

pub async fn migrate_warp_agent_schema(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query(AssertSqlSafe(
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