//! Hand-written GraphQL field behavior (Python `overrides.py`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use async_graphql::dynamic::ResolverContext;
use async_graphql::{Name, Value};
use async_stream::stream;
use futures_util::stream::{self, BoxStream, StreamExt};
use indexmap::IndexMap;
use reqwest::Client;
use serde::Deserialize;

use crate::graphql_embedded::{
    self, cloud_object_output, create_agent_task_output, create_agent_task_via_core,
    issue_task_identity_token, mutation_response, prewarmed_sandbox_config, root_default,
    task_execution_config_field, task_query_output, task_secrets_output,
};
use crate::graphql_fixtures::{
    self, EPOCH, object_metadata, object_permissions, space_owner, updated_cloud_objects,
    user_output,
};

pub use graphql_fixtures::{get_cloud_environments, llm_choice};

pub struct OverrideContext {
    pub http: Client,
    pub core_url: String,
    pub token: String,
}

impl OverrideContext {
    pub fn new(http: Client, core_url: String, token: String) -> Arc<Self> {
        Arc::new(Self {
            http,
            core_url,
            token,
        })
    }
}

pub async fn resolve_override(
    key: &str,
    ctx: &Arc<OverrideContext>,
    resolver: &ResolverContext<'_>,
) -> Result<Option<Value>, async_graphql::Error> {
    match key {
        "RootQuery.user" => Ok(Some(user_output()?)),
        "RootQuery.updatedCloudObjects" => Ok(Some(updated_cloud_objects()?)),
        "RootQuery.listAIConversations" => Ok(Some(
            list_ai_conversations(ctx, conversation_ids_filter(resolver)).await?,
        )),
        "RootQuery.getCloudEnvironments" => Ok(Some(graphql_fixtures::get_cloud_environments()?)),
        "RootQuery.task" => {
            let task_id = graphql_embedded::input_string(resolver, "input", "taskId")
                .unwrap_or_else(|| graphql_embedded::new_task_id());
            Ok(Some(task_query_output(&task_id)))
        }
        "RootQuery.taskSecrets" => {
            let include_gateway =
                graphql_embedded::input_bool(resolver, "input", "includeGateway").unwrap_or(false);
            Ok(Some(task_secrets_output(include_gateway)))
        }
        "RootQuery.cloudObject" => {
            if let Some(uid) = graphql_embedded::input_string(resolver, "input", "uid") {
                if let Some(v) = cloud_object_output(&uid) {
                    return Ok(Some(v));
                }
            }
            Ok(root_default("RootQuery.cloudObject"))
        }
        "Task.executionConfig" => Ok(task_execution_config_field(resolver, None)),
        "RootMutation.updateAgentTask" => {
            Ok(Some(mutation_response("UpdateAgentTaskOutput")))
        }
        "RootMutation.createWorkflow" => Ok(Some(crate::drive_store::create_workflow(resolver)?)),
        "RootMutation.updateWorkflow" => Ok(Some(crate::drive_store::update_workflow(resolver)?)),
        "RootMutation.createFolder" => Ok(Some(crate::drive_store::create_folder(resolver)?)),
        "RootMutation.createNotebook" => Ok(Some(crate::drive_store::create_notebook(resolver)?)),
        "RootMutation.updateNotebook" => Ok(Some(crate::drive_store::update_notebook(resolver)?)),
        "RootMutation.createGenericStringObject" => Ok(Some(
            crate::drive_store::create_generic_string_object(resolver)?,
        )),
        "RootMutation.updateGenericStringObject" => Ok(Some(
            crate::drive_store::update_generic_string_object(resolver)?,
        )),
        "RootMutation.createAgentTask" => {
            let prompt = graphql_embedded::input_string(resolver, "input", "prompt")
                .unwrap_or_else(|| "agent task".into());
            let title = graphql_embedded::input_string(resolver, "input", "title")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| prompt.clone());
            let parent = graphql_embedded::input_string(resolver, "input", "parentRunId");
            let env_uid = graphql_embedded::input_string(resolver, "input", "environmentUid");
            let repo = env_uid.and_then(|uid| {
                crate::environments::environments()
                    .iter()
                    .find(|e| e.uid == uid)
                    .map(|e| format!("https://github.com/{}/{}.git", e.owner, e.repo))
            });
            let task_id = create_agent_task_via_core(
                ctx,
                &prompt,
                &title,
                parent.as_deref(),
                repo.as_deref(),
            )
            .await
            .unwrap_or_else(|_| graphql_embedded::new_task_id());
            Ok(Some(create_agent_task_output(&task_id)))
        }
        "RootMutation.issueTaskIdentityToken" => Ok(Some(issue_task_identity_token())),
        "RootMutation.prewarmedSandboxConfig" => {
            let sandbox_id = graphql_embedded::input_string(resolver, "input", "sandboxId")
                .unwrap_or_else(|| "sandbox".into());
            Ok(Some(prewarmed_sandbox_config(&sandbox_id)))
        }
        key if key.starts_with("RootQuery.") => Ok(root_default(key)),
        key if key.starts_with("RootMutation.") => {
            let field = key.strip_prefix("RootMutation.").unwrap_or(key);
            Ok(Some(crate::sdl_defaults::SdlDefaults::embedded().mutation_output_default(field)))
        }
        _ => Ok(None),
    }
}

impl OverrideContext {
    pub async fn subscription_stream(
        self: &Arc<Self>,
        key: &str,
    ) -> Result<BoxStream<'static, Result<Value, async_graphql::Error>>, async_graphql::Error> {
        if key != "RootSubscription.warpDriveUpdates" {
            return Ok(stream::pending().boxed());
        }
        let ctx = self.clone();
        Ok(Box::pin(stream! {
            let mut seen: Option<HashMap<String, RunSig>> = None;
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                let runs = match core_runs(&ctx).await {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let now = runs_signature(&runs);
                if let Some(prev) = &seen {
                    for (rid, sig) in &now {
                        if prev.get(rid) != Some(sig) {
                            yield Ok(ambient_task_updated(rid));
                        }
                    }
                }
                seen = Some(now);
            }
        }))
    }
}

#[derive(Clone, PartialEq, Eq)]
struct RunSig {
    state: String,
    artifact_count: usize,
    has_session: bool,
}

fn runs_signature(runs: &[RunRow]) -> HashMap<String, RunSig> {
    runs
        .iter()
        .map(|r| {
            (
                r.run_id.clone(),
                RunSig {
                    state: r.state.clone(),
                    artifact_count: r.artifacts.len(),
                    has_session: r.session_id.is_some(),
                },
            )
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn updated_cloud_objects_for_test() -> Result<Value, async_graphql::Error> {
    updated_cloud_objects()
}

fn conversation_ids_filter(resolver: &ResolverContext<'_>) -> Option<HashSet<String>> {
    let input = resolver.args.get("input")?;
    let obj = input.object().ok()?;
    let ids = obj.get("conversationIds")?;
    let list = ids.list().ok()?;
    let out: HashSet<String> = list
        .iter()
        .filter_map(|v| v.string().ok().map(str::to_string))
        .collect();
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
pub(crate) async fn list_ai_for_test(
    ctx: &Arc<OverrideContext>,
) -> Result<Value, async_graphql::Error> {
    list_ai_conversations(ctx, None).await
}

async fn list_ai_conversations(
    ctx: &Arc<OverrideContext>,
    wanted: Option<HashSet<String>>,
) -> Result<Value, async_graphql::Error> {
    let runs = core_runs(ctx).await.unwrap_or_default();
    let space = space_owner();
    let mut conversations = Vec::new();
    for r in runs {
        if wanted.as_ref().is_some_and(|w| !w.contains(&r.run_id)) {
            continue;
        }
        let title = r
            .title
            .clone()
            .filter(|t| !t.is_empty())
            .or_else(|| {
                r.prompt
                    .as_ref()
                    .map(|p| p.chars().take(80).collect::<String>())
            })
            .unwrap_or_else(|| "Agent run".into());
        let mut fmt = IndexMap::new();
        fmt.insert(Name::new("hasTaskList"), Value::from(false));
        let mut usage = IndexMap::new();
        usage.insert(Name::new("conversationId"), Value::from(r.run_id.clone()));
        usage.insert(Name::new("lastUpdated"), Value::from(EPOCH));
        usage.insert(Name::new("title"), Value::from(title.clone()));
        usage.insert(Name::new("usageMetadata"), Value::Object(IndexMap::new()));
        let mut c = IndexMap::new();
        c.insert(Name::new("__typename"), Value::from("AIConversation"));
        c.insert(Name::new("conversationId"), Value::from(r.run_id.clone()));
        c.insert(Name::new("ambientAgentTaskId"), Value::from(r.run_id.clone()));
        c.insert(Name::new("title"), Value::from(title));
        c.insert(Name::new("artifacts"), Value::List(vec![]));
        c.insert(Name::new("finalTaskList"), Value::from(""));
        c.insert(Name::new("harness"), Value::Enum(Name::new("OZ")));
        c.insert(Name::new("format"), Value::Object(fmt));
        c.insert(Name::new("metadata"), Value::Object(object_metadata(&r.run_id, &space)));
        c.insert(Name::new("permissions"), Value::Object(object_permissions(&space)));
        c.insert(Name::new("usage"), Value::Object(usage));
        conversations.push(Value::Object(c));
    }
    let mut ctx_out = IndexMap::new();
    ctx_out.insert(Name::new("serverVersion"), Value::from("rwx"));
    let mut out = IndexMap::new();
    out.insert(
        Name::new("__typename"),
        Value::from("ListAIConversationsOutput"),
    );
    out.insert(Name::new("conversations"), Value::List(conversations));
    out.insert(Name::new("responseContext"), Value::Object(ctx_out));
    Ok(Value::Object(out))
}

fn ambient_task_updated(task_id: &str) -> Value {
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| EPOCH.into());
    let mut o = IndexMap::new();
    o.insert(Name::new("taskId"), Value::from(task_id));
    o.insert(Name::new("taskUpdatedTs"), Value::from(now));
    Value::Object(o)
}

#[derive(Debug, Deserialize)]
struct RunsResponse {
    runs: Vec<RunRow>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RunRow {
    pub(crate) run_id: String,
    state: String,
    #[serde(default)]
    artifacts: Vec<serde_json::Value>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    prompt: Option<String>,
}

#[cfg(test)]
pub(crate) async fn core_runs_for_test(
    ctx: &Arc<OverrideContext>,
) -> Result<Vec<RunRow>, async_graphql::Error> {
    core_runs(ctx).await
}

async fn core_runs(ctx: &Arc<OverrideContext>) -> Result<Vec<RunRow>, async_graphql::Error> {
    let url = format!("{}/api/v1/agent/runs", ctx.core_url.trim_end_matches('/'));
    let resp = ctx
        .http
        .get(url)
        .header("authorization", format!("Bearer {}", ctx.token))
        .send()
        .await
        .map_err(|e| async_graphql::Error::new(e.to_string()))?;
    let body: RunsResponse = resp
        .json()
        .await
        .map_err(|e| async_graphql::Error::new(e.to_string()))?;
    Ok(body.runs)
}