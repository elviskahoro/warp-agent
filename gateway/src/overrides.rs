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

use crate::environments;

const EPOCH: &str = "1970-01-01T00:00:00Z";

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
        _ => {
            let _ = resolver;
            Ok(None)
        }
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

fn user_output() -> Result<Value, async_graphql::Error> {
    let mut profile = IndexMap::new();
    profile.insert(Name::new("uid"), Value::from("owner"));
    profile.insert(Name::new("displayName"), Value::from("Owner"));
    profile.insert(Name::new("needsSsoLink"), Value::from(false));

    let choice = llm_choice();
    let mut llms = IndexMap::new();
    llms.insert(Name::new("defaultId"), Value::from("rwx-claude"));
    llms.insert(Name::new("choices"), Value::List(vec![choice.clone()]));

    let mut llm_block = IndexMap::new();
    for key in [
        "agentMode",
        "planning",
        "coding",
        "cliAgent",
        "computerUseAgent",
    ] {
        llm_block.insert(Name::new(key), Value::Object(llms.clone()));
    }

    let mut user = IndexMap::new();
    user.insert(Name::new("profile"), Value::Object(profile));
    user.insert(Name::new("llms"), Value::Object(llm_block));
    user.insert(Name::new("isOnboarded"), Value::from(true));
    user.insert(Name::new("isOnWorkDomain"), Value::from(false));
    user.insert(Name::new("globalSkills"), Value::List(vec![]));
    user.insert(Name::new("experiments"), Value::List(vec![]));

    let mut out = IndexMap::new();
    out.insert(Name::new("principalType"), Value::Enum(Name::new("USER")));
    out.insert(Name::new("apiKeyOwnerType"), Value::Enum(Name::new("Team")));
    out.insert(Name::new("user"), Value::Object(user));
    Ok(Value::Object(out))
}

fn llm_choice() -> Value {
    let mut meta = IndexMap::new();
    meta.insert(Name::new("requestMultiplier"), Value::from(1));
    meta.insert(Name::new("creditMultiplier"), Value::from(0.0));
    let mut host = IndexMap::new();
    host.insert(Name::new("enabled"), Value::from(true));
    host.insert(Name::new("modelRoutingHost"), Value::Enum(Name::new("DIRECT_API")));
    let mut window = IndexMap::new();
    window.insert(Name::new("isConfigurable"), Value::from(false));
    window.insert(Name::new("min"), Value::from(200_000i64));
    window.insert(Name::new("max"), Value::from(200_000i64));
    window.insert(Name::new("default"), Value::from(200_000i64));
    let mut m = IndexMap::new();
    m.insert(Name::new("id"), Value::from("rwx-claude"));
    m.insert(Name::new("displayName"), Value::from("Claude (RWX)"));
    m.insert(Name::new("baseModelName"), Value::from("claude"));
    m.insert(Name::new("visionSupported"), Value::from(false));
    m.insert(Name::new("provider"), Value::Enum(Name::new("ANTHROPIC")));
    m.insert(Name::new("usageMetadata"), Value::Object(meta));
    m.insert(
        Name::new("hostConfigs"),
        Value::List(vec![Value::Object(host)]),
    );
    m.insert(Name::new("contextWindow"), Value::Object(window));
    Value::Object(m)
}

#[cfg(test)]
pub(crate) fn updated_cloud_objects_for_test() -> Result<Value, async_graphql::Error> {
    updated_cloud_objects()
}

fn updated_cloud_objects() -> Result<Value, async_graphql::Error> {
    let space = space_owner();
    let mut objects = Vec::new();
    for e in environments::environments() {
        let model = serde_json::json!({
            "name": e.name,
            "github_repos": [{"owner": e.owner, "repo": e.repo}],
            "source_repos": [{"code_forge": "GITHUB", "owner": e.owner, "repo": e.repo}],
        });
        let mut o = IndexMap::new();
        o.insert(
            Name::new("__typename"),
            Value::from("GenericStringObject"),
        );
        o.insert(
            Name::new("format"),
            Value::Enum(Name::new("JsonCloudEnvironment")),
        );
        o.insert(Name::new("serializedModel"), Value::from(model.to_string()));
        o.insert(Name::new("metadata"), Value::Object(object_metadata(&e.uid, &space)));
        o.insert(Name::new("permissions"), Value::Object(object_permissions(&space)));
        objects.push(Value::Object(o));
    }
    let mut ctx = IndexMap::new();
    ctx.insert(Name::new("serverVersion"), Value::from("rwx"));
    let mut out = IndexMap::new();
    out.insert(
        Name::new("__typename"),
        Value::from("UpdatedCloudObjectsOutput"),
    );
    out.insert(Name::new("genericStringObjects"), Value::List(objects));
    out.insert(Name::new("responseContext"), Value::Object(ctx));
    Ok(Value::Object(out))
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
    let runs = core_runs(ctx).await?;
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

fn space_owner() -> IndexMap<Name, Value> {
    let mut s = IndexMap::new();
    s.insert(Name::new("type"), Value::Enum(Name::new("User")));
    s.insert(Name::new("uid"), Value::from("owner"));
    s
}

fn object_metadata(uid: &str, space: &IndexMap<Name, Value>) -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("uid"), Value::from(uid));
    m.insert(Name::new("creatorUid"), Value::from("owner"));
    m.insert(Name::new("isWelcomeObject"), Value::from(false));
    m.insert(Name::new("metadataLastUpdatedTs"), Value::from(EPOCH));
    m.insert(Name::new("revisionTs"), Value::from(EPOCH));
    m.insert(Name::new("parent"), Value::Object(space.clone()));
    m
}

fn object_permissions(space: &IndexMap<Name, Value>) -> IndexMap<Name, Value> {
    let mut p = IndexMap::new();
    p.insert(Name::new("guests"), Value::List(vec![]));
    p.insert(Name::new("lastUpdatedTs"), Value::from(EPOCH));
    p.insert(Name::new("space"), Value::Object(space.clone()));
    p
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