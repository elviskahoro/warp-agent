//! In-memory run store with optional disk persistence.

use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::jsonlite::{escape, string_field};

pub const QUEUED: &str = "QUEUED";
pub const INPROGRESS: &str = "INPROGRESS";
pub const SUCCEEDED: &str = "SUCCEEDED";
pub const FAILED: &str = "FAILED";
pub const CANCELLED: &str = "CANCELLED";
const TS: &str = "1970-01-01T00:00:00Z";

#[derive(Clone, Debug)]
pub struct Run {
    pub run_id: String,
    pub title: String,
    pub prompt: String,
    pub state: String,
    pub summary: String,
    pub parent: String,
    pub repo: String,
    pub session_link: String,
    pub artifacts: Vec<String>,
    pub term: Vec<String>,
}

impl Run {
    fn new(run_id: String, title: String, prompt: String) -> Self {
        Self {
            run_id,
            title,
            prompt,
            state: QUEUED.to_string(),
            summary: String::new(),
            session_link: String::new(),
            repo: String::new(),
            parent: String::new(),
            artifacts: Vec::new(),
            term: Vec::new(),
        }
    }

    pub fn is_terminal(&self) -> bool {
        self.state == SUCCEEDED || self.state == FAILED || self.state == CANCELLED
    }

    pub fn to_json(&self, children: &str) -> String {
        let arts: String = self.artifacts.join(",");
        let link = if self.session_link.is_empty() {
            "null".to_string()
        } else {
            format!("\"{}\"", escape(&self.session_link))
        };
        let par = if self.parent.is_empty() {
            "null".to_string()
        } else {
            format!("\"{}\"", escape(&self.parent))
        };
        let running = if self.state == INPROGRESS { "true" } else { "false" };
        let status = if self.summary.is_empty() {
            "null".to_string()
        } else {
            format!("{{\"message\":\"{}\"}}", escape(&self.summary))
        };
        let session_id = if self.term.is_empty() {
            "null".to_string()
        } else {
            format!("\"{}\"", self.run_id)
        };
        format!(
            concat!(
                "{{\"task_id\":\"{run_id}\",\"run_id\":\"{run_id}\",\"title\":\"{title}\",",
                "\"state\":\"{state}\",\"prompt\":\"{prompt}\",\"created_at\":\"{ts}\",",
                "\"started_at\":null,\"updated_at\":\"{ts}\",\"status_message\":{status},",
                "\"session_id\":{session_id},\"session_link\":{link},",
                "\"creator\":{{\"type\":\"user\",\"uid\":\"owner\",\"display_name\":\"Owner\"}},",
                "\"conversation_id\":null,\"request_usage\":null,",
                "\"is_sandbox_running\":{running},\"parent_run_id\":{par},",
                "\"artifacts\":[{arts}],\"children\":[{children}]}}"
            ),
            run_id = self.run_id,
            title = escape(&self.title),
            state = self.state,
            prompt = escape(&self.prompt),
            ts = TS,
            status = status,
            session_id = session_id,
            link = link,
            running = running,
            par = par,
            arts = arts,
            children = children,
        )
    }
}

fn esc_line(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

fn unesc_line(s: &str) -> String {
    let mut out = String::new();
    let mut esc = false;
    for ch in s.chars() {
        if esc {
            if ch == 'n' {
                out.push('\n');
            } else {
                out.push(ch);
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else {
            out.push(ch);
        }
    }
    out
}

pub struct RunStore {
    pub runs: Vec<Run>,
    prefix: String,
    uuids: bool,
    dir: Option<PathBuf>,
    pg: Option<std::sync::Arc<sqlx::PgPool>>,
    checkpoint: Option<crate::runs_pg::RunCheckpoint>,
}

impl RunStore {
    pub fn new() -> Self {
        Self {
            runs: Vec::new(),
            prefix: "run-".to_string(),
            uuids: false,
            dir: None,
            pg: None,
            checkpoint: None,
        }
    }

    pub async fn from_postgres(
        pool: sqlx::PgPool,
        checkpoint: crate::runs_pg::RunCheckpoint,
    ) -> Self {
        let pool = std::sync::Arc::new(pool);
        let runs = crate::runs_pg::load_runs(&pool)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("run store: postgres load failed: {e}");
                Vec::new()
            });
        Self {
            runs,
            prefix: "run-".to_string(),
            uuids: true,
            dir: None,
            pg: Some(pool),
            checkpoint: Some(checkpoint),
        }
    }

    pub fn with_options(uuids: bool, dir: Option<PathBuf>) -> Self {
        let mut store = Self {
            runs: Vec::new(),
            prefix: "run-".to_string(),
            uuids,
            dir: dir.clone(),
            pg: None,
            checkpoint: None,
        };
        if let Some(ref d) = dir {
            if let Err(e) = fs::create_dir_all(d) {
                tracing::warn!("run store: cannot use {:?}: {e}", d);
                store.dir = None;
            } else {
                store.load_from_dir(d);
            }
        }
        store
    }

    pub fn from_env() -> Self {
        let dir = std::env::var("WARP_DATA_DIR").ok().map(PathBuf::from);
        Self::with_options(true, dir)
    }

    fn load_from_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("run") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let lines: Vec<&str> = text.split('\n').collect();
            if lines.len() < 5 {
                continue;
            }
            let mut r = Run::new(
                unesc_line(lines[0]),
                unesc_line(lines[1]),
                unesc_line(lines[2]),
            );
            r.state = unesc_line(lines[3]);
            r.summary = unesc_line(lines[4]);
            for line in lines.iter().skip(5) {
                if line.is_empty() {
                    continue;
                }
                let v = unesc_line(line);
                if v.starts_with('{') {
                    r.artifacts.push(v);
                } else if let Some(rest) = v.strip_prefix("L:") {
                    r.session_link = rest.to_string();
                } else if let Some(rest) = v.strip_prefix("P:") {
                    r.parent = rest.to_string();
                } else if let Some(rest) = v.strip_prefix("R:") {
                    r.repo = rest.to_string();
                } else if let Some(rest) = v.strip_prefix("T:") {
                    r.term.push(rest.to_string());
                }
            }
            self.runs.push(r);
        }
    }

    fn save(&self, i: usize) {
        self.persist(i);
        let Some(ref dir) = self.dir else {
            return;
        };
        let r = &self.runs[i];
        let mut text = format!(
            "{}\n{}\n{}\n{}\n{}\nL:{}\nR:{}\nP:{}",
            esc_line(&r.run_id),
            esc_line(&r.title),
            esc_line(&r.prompt),
            esc_line(&r.state),
            esc_line(&r.summary),
            esc_line(&r.session_link),
            esc_line(&r.repo),
            esc_line(&r.parent),
        );
        for a in &r.artifacts {
            text.push('\n');
            text.push_str(&esc_line(a));
        }
        for t in &r.term {
            text.push_str("\nT:");
            text.push_str(&esc_line(t));
        }
        let path = dir.join(format!("{}.run", r.run_id));
        if let Err(e) = fs::write(path, text) {
            tracing::warn!("run store: write failed: {e}");
        }
    }

    fn persist(&self, i: usize) {
        if let Some(ref pool) = self.pg {
            crate::runs_pg::persist_run(pool, &self.runs[i]);
        }
    }

    pub fn children_json(&self, run_id: &str) -> String {
        self.runs
            .iter()
            .filter(|r| r.parent == run_id)
            .map(|r| format!("\"{}\"", r.run_id))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn run_json(&self, i: usize) -> String {
        let children = self.children_json(&self.runs[i].run_id);
        self.runs[i].to_json(&children)
    }

    pub fn create(
        &mut self,
        prompt: &str,
        title: &str,
        repo: &str,
        parent: &str,
    ) -> String {
        let run_id = if self.uuids {
            Uuid::new_v4().to_string()
        } else {
            format!("{}{}", self.prefix, self.runs.len() + 1)
        };
        let mut run = Run::new(run_id.clone(), title.to_string(), prompt.to_string());
        run.repo = repo.to_string();
        run.parent = parent.to_string();
        self.runs.push(run);
        self.save(self.runs.len() - 1);
        run_id
    }

    pub fn find(&self, run_id: &str) -> Option<usize> {
        self.runs.iter().position(|r| r.run_id == run_id)
    }

    pub fn start(&mut self, run_id: &str) {
        if let Some(i) = self.find(run_id) {
            if !self.runs[i].is_terminal() {
                self.runs[i].state = INPROGRESS.to_string();
                self.save(i);
            }
        }
    }

    pub fn cancel(&mut self, run_id: &str) {
        if let Some(i) = self.find(run_id) {
            if !self.runs[i].is_terminal() {
                self.runs[i].state = CANCELLED.to_string();
                self.save(i);
            }
        }
    }

    pub fn requeue(&mut self, run_id: &str) {
        if let Some(i) = self.find(run_id) {
            self.runs[i].state = QUEUED.to_string();
            self.runs[i].summary.clear();
            self.save(i);
        }
    }

    pub fn set_session_link(&mut self, run_id: &str, link: &str) {
        if link.is_empty() {
            return;
        }
        if let Some(i) = self.find(run_id) {
            self.runs[i].session_link = link.to_string();
            self.save(i);
        }
    }

    pub fn add_terminal(&mut self, run_id: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(i) = self.find(run_id) {
            self.runs[i].term.push(text.to_string());
            self.save(i);
        }
    }

    pub fn add_artifact(&mut self, run_id: &str, artifact_json: &str) {
        if !artifact_json.starts_with('{') {
            return;
        }
        if let Some(i) = self.find(run_id) {
            self.runs[i].artifacts.push(artifact_json.to_string());
            self.save(i);
        }
    }

    pub fn finish(&mut self, run_id: &str, ok: bool, summary: &str) {
        if let Some(i) = self.find(run_id) {
            if !self.runs[i].is_terminal() {
                self.runs[i].state = if ok { SUCCEEDED } else { FAILED }.to_string();
                self.runs[i].summary = summary.to_string();
                self.save(i);
                let state = self.runs[i].state.clone();
                crate::runs_pg::fire_checkpoint(&self.checkpoint, run_id, &state);
            }
        }
    }
}

/// Parse `parent_run_id` from agent/run body.
pub fn parent_from_body(body: &str) -> String {
    string_field(body, "parent_run_id")
}