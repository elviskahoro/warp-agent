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
        "RootMutation.trashObject" => Ok(Some(crate::drive_store::trash_object(resolver)?)),
        "RootMutation.untrashObject" => Ok(Some(crate::drive_store::untrash_object(resolver)?)),
        "RootMutation.moveObject" => Ok(Some(crate::drive_store::move_object(resolver)?)),
        "RootMutation.updateFolder" => Ok(Some(crate::drive_store::update_folder(resolver)?)),
        "RootMutation.deleteObject" => Ok(Some(crate::drive_store::delete_object(resolver)?)),
        "RootMutation.emptyTrash" => Ok(Some(crate::drive_store::empty_trash(resolver)?)),
        "RootMutation.bulkCreateObjects" => {
            Ok(Some(crate::drive_store::bulk_create_objects(resolver)?))
        }
        "RootMutation.addObjectGuests" => {
            Ok(Some(crate::drive_store::add_object_guests(resolver)?))
        }
        "RootMutation.updateObjectGuests" => {
            Ok(Some(crate::drive_store::update_object_guests(resolver)?))
        }
        "RootMutation.removeObjectGuest" => {
            Ok(Some(crate::drive_store::remove_object_guest(resolver)?))
        }
        "RootMutation.setObjectLinkPermissions" => {
            Ok(Some(crate::drive_store::set_object_link_permissions(resolver)?))
        }
        "RootMutation.removeObjectLinkPermissions" => {
            Ok(Some(crate::drive_store::remove_object_link_permissions(resolver)?))
        }
        "RootMutation.leaveObject" => Ok(Some(crate::drive_store::leave_object(resolver)?)),
        "RootMutation.transferWorkflowOwner" => {
            Ok(Some(crate::drive_store::transfer_workflow_owner(resolver)?))
        }
        "RootMutation.transferNotebookOwner" => {
            Ok(Some(crate::drive_store::transfer_notebook_owner(resolver)?))
        }
        "RootMutation.transferGenericStringObjectOwner" => {
            Ok(Some(crate::drive_store::transfer_generic_string_object_owner(resolver)?))
        }
        "RootMutation.grabNotebookEditAccess" | "RootMutation.giveUpNotebookEditAccess" => {
            Ok(Some(crate::drive_store::update_notebook_edit_access(resolver)?))
        }
        "RootMutation.createManagedMcpClientConfig" => {
            Ok(Some(crate::drive_store::create_managed_mcp_client_config(resolver)?))
        }
        "RootMutation.createManagedMcpClientConfigs" => {
            Ok(Some(crate::drive_store::create_managed_mcp_client_configs(resolver)?))
        }
        "RootMutation.createTeam" => Ok(Some(crate::local_mutations::create_team(resolver)?)),
        "RootMutation.renameTeam" => Ok(Some(crate::local_mutations::rename_team(resolver)?)),
        "RootMutation.setTeamDiscoverability" => {
            Ok(Some(crate::local_mutations::set_team_discoverability(resolver)?))
        }
        "RootMutation.setTeamMemberRole" => {
            Ok(Some(crate::local_mutations::set_team_member_role(resolver)?))
        }
        "RootMutation.removeUserFromTeam" => {
            Ok(Some(crate::local_mutations::remove_user_from_team(resolver)?))
        }
        "RootMutation.removeUserFromWorkspace" => {
            Ok(Some(crate::local_mutations::remove_user_from_workspace(resolver)?))
        }
        "RootMutation.sendTeamInviteEmail" => {
            Ok(Some(crate::local_mutations::send_team_invite_email(resolver)?))
        }
        "RootMutation.deleteTeamInvite" => {
            Ok(Some(crate::local_mutations::delete_team_invite(resolver)?))
        }
        "RootMutation.addInviteLinkDomainRestriction" => {
            Ok(Some(crate::local_mutations::add_invite_link_domain_restriction(resolver)?))
        }
        "RootMutation.deleteInviteLinkDomainRestriction" => Ok(Some(
            crate::local_mutations::delete_invite_link_domain_restriction(resolver)?,
        )),
        "RootMutation.setIsInviteLinkEnabled" => {
            Ok(Some(crate::local_mutations::set_is_invite_link_enabled(resolver)?))
        }
        "RootMutation.resetInviteLinks" => {
            Ok(Some(crate::local_mutations::reset_invite_links(resolver)?))
        }
        "RootMutation.transferTeamOwnership" => {
            Ok(Some(crate::local_mutations::transfer_team_ownership(resolver)?))
        }
        "RootMutation.joinTeamInWorkspace" => {
            Ok(Some(crate::local_mutations::join_team(resolver, "JoinTeamInWorkspaceOutput")?))
        }
        "RootMutation.joinTeamWithTeamDiscovery" => Ok(Some(
            crate::local_mutations::join_team(resolver, "JoinTeamWithTeamDiscoveryOutput")?,
        )),
        "RootMutation.joinWorkspaceFromDiscovery" => Ok(Some(
            crate::local_mutations::join_team(resolver, "JoinWorkspaceFromDiscoveryOutput")?,
        )),
        "RootMutation.updateUserSettings" => {
            Ok(Some(crate::local_mutations::update_user_settings(resolver)?))
        }
        "RootMutation.updateWorkspaceSettings" => {
            Ok(Some(crate::local_mutations::update_workspace_settings(resolver)?))
        }
        "RootMutation.setUserIsOnboarded" => {
            Ok(Some(crate::local_mutations::set_user_is_onboarded(resolver)?))
        }
        "RootMutation.updateOnboardingSurveyStatus" => {
            Ok(Some(crate::local_mutations::update_onboarding_survey_status(resolver)?))
        }
        "RootMutation.sendOnboardingSurveyResponses" => {
            Ok(Some(crate::local_mutations::send_onboarding_survey_responses(resolver)?))
        }
        "RootMutation.sendReferralInviteEmails" => {
            Ok(Some(crate::local_mutations::send_referral_invite_emails(resolver)?))
        }
        "RootMutation.generateUniqueUpgradePromoCode" => {
            Ok(Some(crate::local_mutations::generate_unique_upgrade_promo_code(resolver)?))
        }
        "RootMutation.createManagedSecret" => {
            Ok(Some(crate::local_mutations::create_managed_secret(resolver)?))
        }
        "RootMutation.updateManagedSecret" => {
            Ok(Some(crate::local_mutations::update_managed_secret(resolver)?))
        }
        "RootMutation.deleteManagedSecret" => {
            Ok(Some(crate::local_mutations::delete_managed_secret(resolver)?))
        }
        "RootMutation.generateApiKey" => {
            Ok(Some(crate::local_mutations::generate_api_key(resolver)?))
        }
        "RootMutation.expireApiKey" => Ok(Some(crate::local_mutations::expire_api_key(resolver)?)),
        "RootMutation.mintCustomToken" => {
            Ok(Some(crate::local_mutations::mint_custom_token(resolver)?))
        }
        "RootMutation.upsertRunner" => Ok(Some(crate::local_mutations::upsert_runner(resolver)?)),
        "RootMutation.deleteRunner" => Ok(Some(crate::local_mutations::delete_runner(resolver)?)),
        "RootQuery.getRunners" => Ok(Some(crate::local_mutations::get_runners_output()?)),
        "RootMutation.createFileArtifactUploadTarget" => {
            Ok(Some(crate::local_mutations::create_file_artifact_upload_target(resolver)?))
        }
        "RootMutation.confirmFileArtifactUpload" => {
            Ok(Some(crate::local_mutations::confirm_file_artifact_upload(resolver)?))
        }
        "RootMutation.shareBlock" => Ok(Some(crate::local_mutations::share_block(resolver)?)),
        "RootMutation.unshareBlock" => Ok(Some(crate::local_mutations::unshare_block(resolver)?)),
        "RootMutation.createAnonymousUser" => {
            Ok(Some(crate::local_mutations::create_anonymous_user(resolver)?))
        }
        "RootMutation.createSimpleIntegration" => {
            Ok(Some(crate::local_mutations::create_simple_integration(resolver)?))
        }
        "RootMutation.startChatGPTLink" => {
            Ok(Some(crate::local_mutations::start_chatgpt_link(resolver)?))
        }
        "RootMutation.disconnectChatGPT" => {
            Ok(Some(crate::local_mutations::disconnect_chatgpt(resolver)?))
        }
        "RootMutation.purchaseUsage" => Ok(Some(crate::local_mutations::purchase_usage(resolver)?)),
        "RootMutation.stripeBillingPortal" => {
            Ok(Some(crate::local_mutations::stripe_billing_portal(resolver)?))
        }
        "RootMutation.generateDialogue" => {
            Ok(Some(crate::local_mutations::generate_dialogue(resolver)?))
        }
        "RootMutation.generateCommands" => {
            Ok(Some(crate::local_mutations::generate_commands(resolver)?))
        }
        "RootMutation.generateMetadataForCommand" => {
            Ok(Some(crate::local_mutations::generate_metadata_for_command(resolver)?))
        }
        "RootMutation.generateCodeEmbeddings" => {
            Ok(Some(crate::local_mutations::generate_code_embeddings(resolver)?))
        }
        "RootMutation.populateMerkleTreeCache" => {
            Ok(Some(crate::local_mutations::populate_merkle_tree_cache(resolver)?))
        }
        "RootMutation.updateMerkleTree" => {
            Ok(Some(crate::local_mutations::update_merkle_tree(resolver)?))
        }
        "RootMutation.recordObjectAction" => {
            Ok(Some(crate::local_mutations::record_object_action(resolver)?))
        }
        "RootMutation.deleteConversation" => {
            Ok(Some(crate::local_mutations::delete_conversation(resolver)?))
        }
        "RootMutation.provideNegativeFeedbackResponseForAiConversation" => {
            Ok(Some(crate::local_mutations::provide_negative_feedback(resolver)?))
        }
        "RootMutation.reportHarnessTransport" => {
            Ok(Some(crate::local_mutations::report_harness_transport(resolver)?))
        }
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