//! Embedded / self-hosted GraphQL behavior beyond Python's four overrides:
//! root query stubs, execution bootstrap (`task` / `taskSecrets`), and core-backed mutations.

use std::collections::HashMap;
use std::sync::OnceLock;

use async_graphql::dynamic::ResolverContext;
use async_graphql::{Name, Value};
use indexmap::IndexMap;
use serde::Deserialize;
use uuid::Uuid;

use crate::environments;
use crate::graphql_fixtures::{self, EPOCH, object_metadata, object_permissions, space_owner};

pub(crate) fn response_output(typename: &str, fields: IndexMap<Name, Value>) -> Value {
    let mut out = fields;
    out.insert(Name::new("__typename"), Value::from(typename));
    if !out.contains_key(&Name::new("responseContext")) {
        out.insert(
            Name::new("responseContext"),
            Value::Object(graphql_fixtures::response_context()),
        );
    }
    Value::Object(out)
}

pub fn response_only(typename: &str) -> Value {
    response_output(typename, IndexMap::new())
}

fn arg_string(resolver: &ResolverContext<'_>, key: &str) -> Option<String> {
    resolver
        .args
        .get(key)
        .and_then(|v| v.string().ok().map(str::to_string))
}

pub(crate) fn input_string(
    resolver: &ResolverContext<'_>,
    input: &str,
    field: &str,
) -> Option<String> {
    let root = resolver.args.get(input)?;
    let obj = root.object().ok()?;
    obj.get(field)
        .and_then(|v| v.string().ok().map(str::to_string))
}

pub(crate) fn input_bool(resolver: &ResolverContext<'_>, input: &str, field: &str) -> Option<bool> {
    let root = resolver.args.get(input)?;
    let obj = root.object().ok()?;
    obj.get(field).and_then(|v| v.boolean().ok())
}

pub(crate) fn input_nested_string(
    resolver: &ResolverContext<'_>,
    input: &str,
    nested: &str,
    field: &str,
) -> Option<String> {
    let root = resolver.args.get(input)?.object().ok()?;
    let nested_obj = root.get(&Name::new(nested))?.object().ok()?;
    nested_obj
        .get(&Name::new(field))
        .and_then(|v| v.string().ok().map(str::to_string))
}

pub(crate) fn input_nested_enum_name(
    resolver: &ResolverContext<'_>,
    input: &str,
    nested: &str,
    field: &str,
) -> Option<String> {
    let root = resolver.args.get(input)?.object().ok()?;
    let nested_obj = root.get(&Name::new(nested))?.object().ok()?;
    nested_obj
        .get(&Name::new(field))
        .and_then(|v| v.enum_name().ok().map(|n| n.to_string()))
}

/// Map `RootQuery.<field>` / `RootMutation.<field>` to a minimal success union value.
static ROOT_DEFAULTS: OnceLock<HashMap<&'static str, Value>> = OnceLock::new();

fn root_defaults() -> &'static HashMap<&'static str, Value> {
    ROOT_DEFAULTS.get_or_init(|| {
        let mut m = HashMap::new();
        let q = [
            ("RootQuery.apiKeys", "APIKeyPropertiesOutput"),
            ("RootQuery.cloudObject", "CloudObjectOutput"),
            ("RootQuery.codebaseContextConfig", "CodebaseContextConfigOutput"),
            ("RootQuery.freeAvailableModels", "FreeAvailableModelsOutput"),
            ("RootQuery.getIntegrationsUsingEnvironment", "GetIntegrationsUsingEnvironmentOutput"),
            ("RootQuery.getOAuthConnectTxStatus", "GetOAuthConnectTxStatusOutput"),
            ("RootQuery.getRelevantFragments", "GetRelevantFragmentsOutput"),
            ("RootQuery.getRunners", "GetRunnersOutput"),
            ("RootQuery.harnessAuthSecrets", "HarnessAuthSecretsOutput"),
            ("RootQuery.listWarpDevImages", "ListWarpDevImagesOutput"),
            ("RootQuery.managedSecrets", "ManagedSecretsOutput"),
            ("RootQuery.pricingInfo", "PricingInfoOutput"),
            ("RootQuery.rerankFragments", "RerankFragmentsOutput"),
            ("RootQuery.scheduledAgentHistory", "ScheduledAgentHistoryOutput"),
            (
                "RootQuery.setupFailureDebugAuthorization",
                "SetupFailureDebugAuthorizationOutput",
            ),
            ("RootQuery.simpleIntegrations", "SimpleIntegrationsOutput"),
            (
                "RootQuery.suggestCloudEnvironmentImage",
                "SuggestCloudEnvironmentImageOutput",
            ),
            ("RootQuery.syncMerkleTree", "SyncMerkleTreeOutput"),
            ("RootQuery.taskGitCredentials", "TaskGitCredentialsOutput"),
            ("RootQuery.tuiOnboardingMarkers", "TuiOnboardingMarkersOutput"),
            ("RootQuery.userGithubInfo", "UserGithubInfoOutput"),
            ("RootQuery.userRepoAuthStatus", "UserRepoAuthStatusOutput"),
        ];
        for (k, t) in q {
            m.insert(k, response_only(t));
        }
        // Extra list/object fields clients often select at the root.
        m.insert(
            "RootQuery.apiKeys",
            response_output(
                "APIKeyPropertiesOutput",
                IndexMap::from([(Name::new("apiKeys"), Value::List(vec![]))]),
            ),
        );
        m.insert(
            "RootQuery.managedSecrets",
            response_output(
                "ManagedSecretsOutput",
                IndexMap::from([(Name::new("managedSecrets"), Value::List(vec![]))]),
            ),
        );
        m.insert(
            "RootQuery.syncMerkleTree",
            response_output(
                "SyncMerkleTreeOutput",
                IndexMap::from([(Name::new("changedNodes"), Value::List(vec![]))]),
            ),
        );
        m.insert(
            "RootQuery.taskGitCredentials",
            response_output(
                "TaskGitCredentialsOutput",
                IndexMap::from([
                    (
                        Name::new("githubCredentialMode"),
                        Value::Enum(Name::new("LEGACY")),
                    ),
                    (Name::new("credentials"), Value::List(vec![])),
                    (Name::new("failedHosts"), Value::List(vec![])),
                ]),
            ),
        );
        m
    })
}

pub fn root_default(key: &str) -> Option<Value> {
    if let Some(v) = root_defaults().get(key) {
        return Some(v.clone());
    }
    let field = key.strip_prefix("RootQuery.")?;
    crate::sdl_defaults::SdlDefaults::embedded().root_field_value("RootQuery", field)
}

fn default_repo_triple() -> (String, String, String) {
    if let Some(e) = environments::environments().first() {
        return (
            "GITHUB".into(),
            e.owner.clone(),
            e.repo.clone(),
        );
    }
    if let Ok(repo_url) = std::env::var("WARP_RWX_REPO") {
        if let Some(rest) = repo_url.strip_prefix("https://github.com/") {
            let rest = rest.trim_end_matches(".git");
            if let Some((owner, repo)) = rest.split_once('/') {
                return ("GITHUB".into(), owner.to_string(), repo.to_string());
            }
        }
    }
    ("GITHUB".into(), "warpdotdev".into(), "warp".into())
}

pub fn execution_configuration(task_id: &str, execution_id: &str) -> Value {
    let (forge, owner, name) = default_repo_triple();
    let mut repo = IndexMap::new();
    repo.insert(
        Name::new("forge"),
        Value::Enum(Name::new(forge.as_str())),
    );
    repo.insert(Name::new("owner"), Value::from(owner));
    repo.insert(Name::new("name"), Value::from(name));
    repo.insert(Name::new("ref"), Value::Null);
    repo.insert(Name::new("cloneFrom"), Value::Null);
    repo.insert(Name::new("preserveOrigin"), Value::from(false));
    repo.insert(Name::new("expectedSha"), Value::Null);

    let mut cfg = IndexMap::new();
    cfg.insert(Name::new("taskId"), Value::from(task_id));
    cfg.insert(Name::new("executionId"), Value::from(execution_id));
    cfg.insert(Name::new("conversationId"), Value::Null);
    cfg.insert(Name::new("parentRunId"), Value::Null);
    cfg.insert(
        Name::new("teamId"),
        Value::from("ws-owner"),
    );
    cfg.insert(Name::new("harness"), Value::Enum(Name::new("OZ")));
    cfg.insert(Name::new("modelId"), Value::from("auto"));
    cfg.insert(Name::new("reasoningLevel"), Value::Null);
    cfg.insert(Name::new("profileId"), Value::Null);
    cfg.insert(Name::new("mcpServersJson"), Value::from("{}"));
    cfg.insert(Name::new("skills"), Value::List(vec![]));
    cfg.insert(Name::new("factorySkillDirs"), Value::List(vec![]));
    cfg.insert(Name::new("factoryBranch"), Value::Null);
    cfg.insert(Name::new("computerUseEnabled"), Value::from(false));
    cfg.insert(Name::new("computerUseModelId"), Value::Null);
    cfg.insert(Name::new("inferenceProviders"), Value::Null);
    cfg.insert(
        Name::new("repositories"),
        Value::List(vec![Value::Object(repo)]),
    );
    cfg.insert(Name::new("deferredRepositories"), Value::List(vec![]));
    cfg.insert(Name::new("setupCommands"), Value::List(vec![]));
    cfg.insert(Name::new("providers"), Value::Null);
    cfg.insert(Name::new("sessionSharingAcls"), Value::List(vec![]));
    cfg.insert(Name::new("skipInitialTurn"), Value::from(false));
    cfg.insert(Name::new("idleOnCompleteSeconds"), Value::Null);
    cfg.insert(Name::new("idleOnFailSeconds"), Value::Null);
    cfg.insert(Name::new("snapshotDisabled"), Value::from(false));
    cfg.insert(Name::new("agentHookSources"), Value::List(vec![]));
    Value::Object(cfg)
}

fn task_object(task_id: &str) -> Value {
    let mut task = IndexMap::new();
    task.insert(Name::new("taskId"), Value::from(task_id));
    task.insert(Name::new("attachments"), Value::List(vec![]));
    Value::Object(task)
}

pub fn task_query_output(task_id: &str) -> Value {
    response_output(
        "TaskOutput",
        IndexMap::from([(Name::new("task"), task_object(task_id))]),
    )
}

fn task_gateway() -> Value {
    let base = std::env::var("WARP_LLM_GATEWAY_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8787/v1".into());
    let api_key = std::env::var("WARP_LLM_GATEWAY_KEY").unwrap_or_else(|_| "embedded".into());
    let model_id = std::env::var("WARP_LLM_MODEL_ID")
        .unwrap_or_else(|_| "3d465513-3896-4a6f-b42a-e0d35911fed7".into());
    let mut cred = IndexMap::new();
    cred.insert(Name::new("type"), Value::from("api_key"));
    cred.insert(Name::new("apiKey"), Value::from(api_key));
    let mut g = IndexMap::new();
    g.insert(Name::new("version"), Value::from(1i64));
    g.insert(Name::new("modelId"), Value::from(model_id));
    g.insert(Name::new("protocol"), Value::from("OPENAI_RESPONSES"));
    g.insert(Name::new("baseUrl"), Value::from(base));
    g.insert(Name::new("model"), Value::from("deployment"));
    g.insert(Name::new("reasoningEffort"), Value::Null);
    g.insert(Name::new("credential"), Value::Object(cred));
    Value::Object(g)
}

pub fn task_secrets_output(include_gateway: bool) -> Value {
    let mut fields = IndexMap::new();
    fields.insert(Name::new("secrets"), Value::List(vec![]));
    if include_gateway {
        fields.insert(Name::new("gateway"), task_gateway());
    } else {
        fields.insert(Name::new("gateway"), Value::Null);
    }
    response_output("TaskSecretsOutput", fields)
}

pub fn task_execution_config_field(
    resolver: &ResolverContext<'_>,
    parent_task_id: Option<&str>,
) -> Option<Value> {
    let execution_id = arg_string(resolver, "executionId").unwrap_or_else(|| "1".into());
    let task_id = parent_task_id
        .map(str::to_string)
        .or_else(|| task_id_from_parent(resolver))
        .unwrap_or_else(|| "embedded-task".into());
    Some(execution_configuration(&task_id, &execution_id))
}

fn task_id_from_parent(resolver: &ResolverContext<'_>) -> Option<String> {
    if let Ok(map) = resolver
        .parent_value
        .try_downcast_ref::<IndexMap<Name, Value>>()
    {
        if let Some(Value::String(s)) = map.get(&Name::new("taskId")) {
            return Some(s.clone());
        }
    }
    None
}

pub fn cloud_object_output(uid: &str) -> Option<Value> {
    if let Some(value) = crate::drive_store::cloud_object_by_uid(uid) {
        return Some(value);
    }
    let space = space_owner();
    for e in environments::environments() {
        if e.uid != uid {
            continue;
        }
        let model = serde_json::json!({
            "name": e.name,
            "github_repos": [{"owner": e.owner, "repo": e.repo}],
            "source_repos": [{"code_forge": "GITHUB", "owner": e.owner, "repo": e.repo}],
        });
        let mut obj = IndexMap::new();
        obj.insert(
            Name::new("__typename"),
            Value::from("GenericStringObject"),
        );
        obj.insert(
            Name::new("format"),
            Value::Enum(Name::new("JsonCloudEnvironment")),
        );
        obj.insert(
            Name::new("serializedModel"),
            Value::from(model.to_string()),
        );
        obj.insert(
            Name::new("metadata"),
            Value::Object(object_metadata(uid, &space)),
        );
        obj.insert(
            Name::new("permissions"),
            Value::Object(object_permissions(&space)),
        );
        return Some(response_output(
            "CloudObjectOutput",
            IndexMap::from([(Name::new("object"), Value::Object(obj))]),
        ));
    }
    None
}

pub fn mutation_response(typename: &str) -> Value {
    response_only(typename)
}

pub fn issue_task_identity_token() -> Value {
    response_output(
        "IssueTaskIdentityTokenOutput",
        IndexMap::from([
            (Name::new("token"), Value::from("embedded-workload-token")),
            (Name::new("expiresAt"), Value::from("2099-01-01T00:00:00Z")),
            (Name::new("issuer"), Value::from("warp-embedded")),
        ]),
    )
}

pub fn create_agent_task_output(task_id: &str) -> Value {
    response_output(
        "CreateAgentTaskOutput",
        IndexMap::from([(Name::new("taskId"), Value::from(task_id))]),
    )
}

#[derive(Deserialize)]
struct CreateRunResponse {
    run_id: String,
}

pub async fn create_agent_task_via_core(
    ctx: &crate::overrides::OverrideContext,
    prompt: &str,
    title: &str,
    parent_run_id: Option<&str>,
    repo: Option<&str>,
) -> Result<String, async_graphql::Error> {
    let mut body = serde_json::json!({ "prompt": prompt, "title": title });
    if let Some(p) = parent_run_id.filter(|s| !s.is_empty()) {
        body["parent_run_id"] = serde_json::Value::String(p.to_string());
    }
    if let Some(r) = repo.filter(|s| !s.is_empty()) {
        body["repo"] = serde_json::Value::String(r.to_string());
    }
    let url = format!("{}/api/v1/agent/run", ctx.core_url.trim_end_matches('/'));
    let resp = ctx
        .http
        .post(url)
        .header("authorization", format!("Bearer {}", ctx.token))
        .json(&body)
        .send()
        .await
        .map_err(|e| async_graphql::Error::new(e.to_string()))?;
    let created: CreateRunResponse = resp
        .json()
        .await
        .map_err(|e| async_graphql::Error::new(e.to_string()))?;
    Ok(created.run_id)
}

pub fn prewarmed_sandbox_config(sandbox_id: &str) -> Value {
    let (forge, owner, name) = default_repo_triple();
    let mut repo = IndexMap::new();
    repo.insert(
        Name::new("forge"),
        Value::Enum(Name::new(forge.as_str())),
    );
    repo.insert(Name::new("owner"), Value::from(owner));
    repo.insert(Name::new("name"), Value::from(name));
    let mut spec = IndexMap::new();
    spec.insert(Name::new("harness"), Value::from("OZ"));
    spec.insert(
        Name::new("repositories"),
        Value::List(vec![Value::Object(repo)]),
    );
    spec.insert(Name::new("deferredRepositories"), Value::List(vec![]));
    spec.insert(Name::new("setupCommands"), Value::List(vec![]));
    spec.insert(Name::new("mcpServersJson"), Value::from("{}"));
    spec.insert(Name::new("skills"), Value::List(vec![]));
    spec.insert(Name::new("factorySkillDirs"), Value::List(vec![]));
    spec.insert(Name::new("computerUseEnabled"), Value::from(false));
    spec.insert(Name::new("providers"), Value::Null);
    let mut fields = IndexMap::new();
    fields.insert(Name::new("__typename"), Value::from("PrewarmedSandboxConfiguration"));
    fields.insert(Name::new("sandboxId"), Value::from(sandbox_id));
    fields.insert(Name::new("fingerprint"), Value::from("embedded"));
    fields.insert(Name::new("preparationKind"), Value::from("assignment"));
    fields.insert(Name::new("runnerPreparationContractVersion"), Value::from(1i64));
    fields.insert(
        Name::new("standbyCredentialRenewalContractVersion"),
        Value::from(1i64),
    );
    fields.insert(Name::new("standbyAssignmentMarginSeconds"), Value::from(60i64));
    fields.insert(Name::new("spec"), Value::Object(spec));
    fields.insert(Name::new("environmentVariables"), Value::List(vec![]));
    fields.insert(
        Name::new("githubCredentialMode"),
        Value::Enum(Name::new("LEGACY")),
    );
    fields.insert(Name::new("gitCredentials"), Value::List(vec![]));
    fields.insert(Name::new("managedSecrets"), Value::List(vec![]));
    fields.insert(Name::new("expiresAt"), Value::from(EPOCH));
    Value::Object(fields)
}

/// Variables fragment for smoke tests (minimal valid inputs per root field).
pub fn smoke_query_variables(field: &str) -> serde_json::Value {
    let rc = serde_json::json!({
        "requestContext": { "clientContext": {}, "osContext": {} }
    });
    match field {
        "freeAvailableModels" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "referrer": null }
        }),
        "cloudObject" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "uid": environments::environments().first().map(|e| e.uid.as_str()).unwrap_or("env") }
        }),
        "getIntegrationsUsingEnvironment" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "environmentId": "env" }
        }),
        "getOAuthConnectTxStatus" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "txId": "tx" }
        }),
        "getRelevantFragments" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": {
                "embeddingConfig": "OPENAI_TEXT_SMALL_3_256",
                "query": "q",
                "repoMetadata": { "path": "/tmp" },
                "rootHash": "hash"
            }
        }),
        "harnessAuthSecrets" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "harness": "OZ" }
        }),
        "listAIConversations" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "conversationIds": null }
        }),
        "managedSecrets" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "cursor": null }
        }),
        "rerankFragments" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "query": "q", "fragments": [] }
        }),
        "scheduledAgentHistory" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "scheduleId": "sched-1" }
        }),
        "setupFailureDebugAuthorization" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": {
                "taskId": "t",
                "workloadToken": "w",
                "participantFirebaseUid": "owner"
            }
        }),
        "simpleIntegrations" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "providers": [] }
        }),
        "suggestCloudEnvironmentImage" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "repos": [{ "owner": "o", "repo": "r" }] }
        }),
        "syncMerkleTree" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": {
                "embeddingConfig": "OPENAI_TEXT_SMALL_3_256",
                "hashedNodes": []
            }
        }),
        "task" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "taskId": "task-1" }
        }),
        "taskSecrets" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "taskId": "task-1", "workloadToken": "wk-test", "includeGateway": true }
        }),
        "taskGitCredentials" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "taskId": "task-1", "workloadToken": "wk-test" }
        }),
        "updatedCloudObjects" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": {
                "forceRefresh": false,
                "folders": null,
                "genericStringObjects": null,
                "notebooks": null,
                "workflows": null
            }
        }),
        "userRepoAuthStatus" => serde_json::json!({
            "requestContext": rc["requestContext"],
            "input": { "repos": [{ "owner": "o", "repo": "r" }] }
        }),
        "listWarpDevImages" => serde_json::json!({}),
        _ => rc,
    }
}

pub fn new_task_id() -> String {
    Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_config_has_repo() {
        let v = execution_configuration("t", "e");
        let Value::Object(obj) = v else {
            panic!("object");
        };
        let Value::List(repos) = obj.get(&Name::new("repositories")).unwrap() else {
            panic!("repos");
        };
        assert!(!repos.is_empty());
    }
}