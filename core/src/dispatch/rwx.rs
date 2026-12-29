//! Cloud dispatch: RWX runs `warp-agent-dispatch`, which executes the same Dagger flow.

use std::process::{Child, Command, Stdio};

use serde_json;
use warp_dispatch_flow::AgentRunParams;

use super::Dispatcher;
use crate::runs::RunStore;

pub struct RwxDispatcher {
    key: String,
    repo: String,
    git_ref: String,
    harness: String,
    public_url: String,
    dispatch_bin: String,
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
            dispatch_bin: std::env::var("WARP_AGENT_DISPATCH_BIN")
                .unwrap_or_else(|_| "warp-agent-dispatch".to_string()),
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
            dispatch_bin: "warp-agent-dispatch".into(),
            children: Vec::new(),
        }
    }

    fn params_json(
        &self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> String {
        let repo = if repo.is_empty() { &self.repo } else { repo };
        let mut p = AgentRunParams::from_dispatch(run_id, prompt, title, repo, checkout);
        if !self.public_url.is_empty() {
            p.core_base_url = self.public_url.clone();
        }
        serde_json::to_string(&p).unwrap_or_default()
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
        let params_json = self.params_json(run_id, prompt, title, repo, checkout);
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
        let static_params = [
            format!("run-id={run_id}"),
            format!("prompt={prompt}"),
            format!("repo={repo}"),
            format!("ref={}", self.git_ref),
            format!("branch=agent/{run_id}"),
            format!("harness={}", self.harness),
            format!("checkout={checkout}"),
            format!("server-root-url={}", self.public_url),
            format!("dispatch-bin={}", self.dispatch_bin),
            format!("flow=dagger"),
        ];
        for p in static_params {
            args.push("--param".to_string());
            args.push(p);
        }
        args.push("--param".to_string());
        args.push(format!("agent-run-params-json={params_json}"));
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