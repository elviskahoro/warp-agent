//! In-process dispatch: DBOS `agent_dagger_dispatch` workflow + Dagger SDK.

use dbos::{EngineOnly, StartOptions, WorkflowRef};
use tokio::task::JoinHandle;
use warp_core::dispatch::Dispatcher;
use warp_core::runs::RunStore;
use warp_dispatch_flow::{run_dagger_flow, AgentRunParams};

pub struct LocalDispatcher {
    tasks: Vec<(JoinHandle<()>, String)>,
    workflow: WorkflowRef<AgentRunParams, (), EngineOnly>,
}

impl LocalDispatcher {
    pub fn new(workflow: WorkflowRef<AgentRunParams, (), EngineOnly>) -> Self {
        Self {
            tasks: Vec::new(),
            workflow,
        }
    }
}

impl Dispatcher for LocalDispatcher {
    fn dispatch(
        &mut self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> bool {
        let params = AgentRunParams::from_dispatch(run_id, prompt, title, repo, checkout);
        let wf = self.workflow.clone();
        let rid = run_id.to_string();
        let handle = tokio::spawn(async move {
            let result = match wf.start_with(params, StartOptions::default()).await {
                Ok(handle) => handle.result().await,
                Err(e) => Err(e),
            };
            if let Err(e) = result {
                tracing::warn!(%rid, error = %e, "agent_dagger_dispatch failed");
            }
        });
        self.tasks.push((handle, run_id.to_string()));
        true
    }

    fn cancel(&mut self, _external_id: &str) {
        if let Some((handle, _)) = self.tasks.pop() {
            handle.abort();
        }
    }

    fn reap(&mut self, _store: &mut RunStore) {
        let mut i = 0;
        while i < self.tasks.len() {
            if self.tasks[i].0.is_finished() {
                let (_handle, _) = self.tasks.remove(i);
            } else {
                i += 1;
            }
        }
    }
}

pub fn register_agent_dagger_workflow(
    dbos: &dbos::DBOS,
) -> Result<WorkflowRef<AgentRunParams, (), EngineOnly>, dbos::Error> {
    dbos.register_workflow("agent_dagger_dispatch", |params: AgentRunParams| async move {
        run_dagger_flow(&params)
            .await
            .map_err(|e| dbos::Error::InvalidArgument {
                operation: "agent_dagger_dispatch".into(),
                detail: e.to_string(),
            })
    })
}