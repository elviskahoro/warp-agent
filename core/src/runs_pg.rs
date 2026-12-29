//! Postgres-backed persistence for agent runs (embedded tursopg).

use std::sync::Arc;

use serde_json::Value;
use sqlx::{AssertSqlSafe, PgPool};

use crate::runs::Run;

pub async fn load_runs(pool: &PgPool) -> Result<Vec<Run>, sqlx::Error> {
    let rows = sqlx::query(AssertSqlSafe(
        "SELECT run_id, title, prompt, state, summary, parent, repo, session_link, artifacts, term
         FROM warp_agent_runs ORDER BY run_id",
    ))
    .fetch_all(pool)
    .await?;
    let mut runs = Vec::with_capacity(rows.len());
    for row in rows {
        use sqlx::Row;
        let artifacts: Value = row.get("artifacts");
        let term: Value = row.get("term");
        let r = Run {
            run_id: row.get("run_id"),
            title: row.get("title"),
            prompt: row.get("prompt"),
            state: row.get("state"),
            summary: row.get("summary"),
            parent: row.get("parent"),
            repo: row.get("repo"),
            session_link: row.get("session_link"),
            artifacts: json_string_list(&artifacts),
            term: json_string_list(&term),
        };
        runs.push(r);
    }
    Ok(runs)
}

fn json_string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub async fn upsert_run(pool: &PgPool, r: &Run) -> Result<(), sqlx::Error> {
    let artifacts = Value::Array(r.artifacts.iter().map(|s| Value::String(s.clone())).collect());
    let term = Value::Array(r.term.iter().map(|s| Value::String(s.clone())).collect());
    sqlx::query(AssertSqlSafe(
        "INSERT INTO warp_agent_runs
            (run_id, title, prompt, state, summary, parent, repo, session_link, artifacts, term)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (run_id) DO UPDATE SET
            title = EXCLUDED.title,
            prompt = EXCLUDED.prompt,
            state = EXCLUDED.state,
            summary = EXCLUDED.summary,
            parent = EXCLUDED.parent,
            repo = EXCLUDED.repo,
            session_link = EXCLUDED.session_link,
            artifacts = EXCLUDED.artifacts,
            term = EXCLUDED.term",
    ))
    .bind(&r.run_id)
    .bind(&r.title)
    .bind(&r.prompt)
    .bind(&r.state)
    .bind(&r.summary)
    .bind(&r.parent)
    .bind(&r.repo)
    .bind(&r.session_link)
    .bind(artifacts)
    .bind(term)
    .execute(pool)
    .await?;
    Ok(())
}

pub type RunCheckpoint = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub fn persist_run(pool: &PgPool, r: &Run) {
    let pool = pool.clone();
    let run = r.clone();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            if let Err(e) = upsert_run(&pool, &run).await {
                tracing::warn!("run store: postgres upsert failed: {e}");
            }
        });
    }
}

pub fn fire_checkpoint(checkpoint: &Option<RunCheckpoint>, run_id: &str, state: &str) {
    let Some(cp) = checkpoint else {
        return;
    };
    cp(run_id, state);
}