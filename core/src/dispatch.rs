//! RWX dispatch (port of `dispatch.mojo`).

use std::process::{Child, Command, Stdio};

use crate::runs::RunStore;

pub trait Dispatcher: Send + Sync {
    fn dispatch(
        &mut self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> bool;
    fn cancel(&mut self, rwx_run_id: &str);
    fn reap(&mut self, store: &mut RunStore);
}

pub struct RecordingDispatcher {
    pub dispatched: Vec<String>,
    pub cancelled: Vec<String>,
    pub ok: bool,
}

impl RecordingDispatcher {
    pub fn new(ok: bool) -> Self {
        Self {
            dispatched: Vec::new(),
            cancelled: Vec::new(),
            ok,
        }
    }
}

impl Dispatcher for RecordingDispatcher {
    fn dispatch(
        &mut self,
        run_id: &str,
        _prompt: &str,
        _title: &str,
        _repo: &str,
        _checkout: &str,
    ) -> bool {
        self.dispatched.push(run_id.to_string());
        self.ok
    }

    fn cancel(&mut self, rwx_run_id: &str) {
        self.cancelled.push(rwx_run_id.to_string());
    }

    fn reap(&mut self, _store: &mut RunStore) {}
}

pub struct RwxDispatcher {
    key: String,
    repo: String,
    git_ref: String,
    harness: String,
    public_url: String,
    children: Vec<(Child, String)>,
}

impl RwxDispatcher {
    pub fn from_env() -> Self {
        Self {
            key: std::env::var("WARP_RWX_DISPATCH_KEY")
                .unwrap_or_else(|_| "agent-run".to_string()),
            repo: std::env::var("WARP_RWX_REPO").unwrap_or_default(),
            git_ref: std::env::var("WARP_RWX_REF").unwrap_or_else(|_| "main".to_string()),
            harness: std::env::var("WARP_RWX_HARNESS").unwrap_or_else(|_| "vercel".to_string()),
            public_url: std::env::var("WARP_PUBLIC_URL").unwrap_or_default(),
            children: Vec::new(),
        }
    }

    pub fn new(
        key: &str,
        repo: &str,
        git_ref: &str,
        harness: &str,
        public_url: &str,
    ) -> Self {
        Self {
            key: key.to_string(),
            repo: repo.to_string(),
            git_ref: git_ref.to_string(),
            harness: harness.to_string(),
            public_url: public_url.to_string(),
            children: Vec::new(),
        }
    }

    pub fn argv(
        &self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> Vec<String> {
        let repo = if repo.is_empty() { &self.repo } else { repo };
        let mut args = vec![
            "rwx".to_string(),
            "dispatch".to_string(),
            self.key.clone(),
            "--ref".to_string(),
            self.git_ref.clone(),
            "--wait".to_string(),
            "--fail-fast".to_string(),
            "--title".to_string(),
            format!("agent: {title}"),
        ];
        let params = [
            format!("run-id={run_id}"),
            format!("prompt={prompt}"),
            format!("repo={repo}"),
            format!("ref={}", self.git_ref),
            format!("branch=agent/{run_id}"),
            format!("harness={}", self.harness),
            format!("checkout={checkout}"),
            format!("server-root-url={}", self.public_url),
        ];
        for p in params {
            args.push("--param".to_string());
            args.push(p);
        }
        args
    }
}

impl Dispatcher for RwxDispatcher {
    fn dispatch(
        &mut self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> bool {
        let args = self.argv(run_id, prompt, title, repo, checkout);
        match Command::new("rwx")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => {
                self.children.push((child, run_id.to_string()));
                true
            }
            Err(e) => {
                tracing::warn!("rwx spawn failed: {e}");
                false
            }
        }
    }

    fn cancel(&mut self, rwx_run_id: &str) {
        if let Ok(mut child) = Command::new("rwx")
            .args(["runs", "cancel", rwx_run_id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            let _ = child.wait();
        }
    }

    fn reap(&mut self, store: &mut RunStore) {
        let mut i = 0;
        while i < self.children.len() {
            match self.children[i].0.try_wait() {
                Ok(Some(status)) => {
                    let code = status.code().unwrap_or(128);
                    if code != 0 && !self.children[i].1.is_empty() {
                        store.finish(
                            &self.children[i].1,
                            false,
                            &format!("rwx dispatch failed with exit code {code}"),
                        );
                    }
                    self.children.remove(i);
                }
                Ok(None) => i += 1,
                Err(_) => {
                    self.children.remove(i);
                }
            }
        }
    }
}