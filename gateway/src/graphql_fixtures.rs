//! Static GraphQL shapes for self-hosted / embedded warp-gateway (parity with Python `overrides.py`).

use indexmap::IndexMap;

use async_graphql::{Name, Value};

use crate::environments;

pub const EPOCH: &str = "1970-01-01T00:00:00Z";

pub fn response_context() -> IndexMap<Name, Value> {
    let mut ctx = IndexMap::new();
    ctx.insert(Name::new("serverVersion"), Value::from("rwx"));
    ctx
}

pub fn space_owner() -> IndexMap<Name, Value> {
    let mut s = IndexMap::new();
    s.insert(Name::new("type"), Value::Enum(Name::new("User")));
    s.insert(Name::new("uid"), Value::from("owner"));
    s
}

fn llm_spec() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("cost"), Value::from(1.0));
    m.insert(Name::new("quality"), Value::from(1.0));
    m.insert(Name::new("speed"), Value::from(1.0));
    m
}

fn llm_pricing() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("discountPercentage"), Value::from(0));
    m
}

pub fn llm_choice() -> Value {
    let mut meta = IndexMap::new();
    meta.insert(Name::new("requestMultiplier"), Value::from(1));
    meta.insert(Name::new("creditMultiplier"), Value::from(0.0));
    let mut host = IndexMap::new();
    host.insert(Name::new("enabled"), Value::from(true));
    host.insert(
        Name::new("modelRoutingHost"),
        Value::Enum(Name::new("DIRECT_API")),
    );
    let mut window = IndexMap::new();
    window.insert(Name::new("isConfigurable"), Value::from(false));
    window.insert(Name::new("min"), Value::from(200_000i64));
    window.insert(Name::new("max"), Value::from(200_000i64));
    window.insert(Name::new("default"), Value::from(200_000i64));
    let mut m = IndexMap::new();
    m.insert(Name::new("id"), Value::from("rwx-claude"));
    m.insert(Name::new("displayName"), Value::from("Claude (RWX)"));
    m.insert(Name::new("baseModelName"), Value::from("claude"));
    m.insert(Name::new("description"), Value::from(""));
    m.insert(Name::new("reasoningLevel"), Value::Null);
    m.insert(Name::new("visionSupported"), Value::from(false));
    m.insert(Name::new("provider"), Value::Enum(Name::new("ANTHROPIC")));
    m.insert(Name::new("usageMetadata"), Value::Object(meta));
    m.insert(
        Name::new("hostConfigs"),
        Value::List(vec![Value::Object(host)]),
    );
    m.insert(Name::new("contextWindow"), Value::Object(window));
    m.insert(Name::new("spec"), Value::Object(llm_spec()));
    m.insert(Name::new("pricing"), Value::Object(llm_pricing()));
    Value::Object(m)
}

fn llms_block() -> IndexMap<Name, Value> {
    let choice = llm_choice();
    let mut llms = IndexMap::new();
    llms.insert(Name::new("defaultId"), Value::from("rwx-claude"));
    llms.insert(
        Name::new("preferredCodexModelId"),
        Value::Null,
    );
    llms.insert(Name::new("choices"), Value::List(vec![choice.clone()]));
    let mut block = IndexMap::new();
    for key in [
        "agentMode",
        "planning",
        "coding",
        "cliAgent",
        "computerUseAgent",
    ] {
        block.insert(Name::new(key), Value::Object(llms.clone()));
    }
    block
}

fn ai_credit_availability() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("available"), Value::from(true));
    m.insert(
        Name::new("denialReason"),
        Value::Enum(Name::new("NONE")),
    );
    m.insert(
        Name::new("creditSource"),
        Value::Enum(Name::new("BASE_LIMIT")),
    );
    m
}

fn purchase_addon_policy() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("enabled"), Value::from(false));
    m.insert(Name::new("premiumEnabled"), Value::from(false));
    m.insert(Name::new("pricePremiumBps"), Value::from(0));
    m
}

fn tier_stub() -> IndexMap<Name, Value> {
    let mut warp_ai = IndexMap::new();
    warp_ai.insert(Name::new("limit"), Value::from(10_000i64));
    warp_ai.insert(Name::new("isCodeSuggestionsToggleable"), Value::from(true));
    warp_ai.insert(Name::new("isPromptSuggestionsToggleable"), Value::from(true));
    warp_ai.insert(Name::new("isNextCommandEnabled"), Value::from(true));
    warp_ai.insert(Name::new("isGitOperationsAiEnabled"), Value::from(true));
    warp_ai.insert(Name::new("isVoiceEnabled"), Value::from(true));
    let mut m = IndexMap::new();
    m.insert(Name::new("name"), Value::from("embedded"));
    m.insert(Name::new("description"), Value::from("Embedded stack"));
    m.insert(Name::new("chargeUnit"), Value::Enum(Name::new("CREDITS")));
    m.insert(
        Name::new("purchaseAddOnCreditsPolicy"),
        Value::Object(purchase_addon_policy()),
    );
    m.insert(Name::new("warpAiPolicy"), Value::Object(warp_ai));
    m
}

fn billing_metadata() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(
        Name::new("customerType"),
        Value::Enum(Name::new("FREE")),
    );
    m.insert(
        Name::new("delinquencyStatus"),
        Value::Enum(Name::new("NO_DELINQUENCY")),
    );
    m.insert(Name::new("serviceAgreements"), Value::List(vec![]));
    m.insert(Name::new("tier"), Value::Object(tier_stub()));
    m.insert(Name::new("aiOverages"), Value::Null);
    m
}

fn workspace_member() -> IndexMap<Name, Value> {
    let mut usage = IndexMap::new();
    usage.insert(Name::new("requestsUsedSinceLastRefresh"), Value::from(0));
    usage.insert(Name::new("usageCentsUsedSinceLastRefresh"), Value::from(0.0));
    let mut m = IndexMap::new();
    m.insert(Name::new("uid"), Value::from("owner"));
    m.insert(Name::new("email"), Value::from("owner@embedded.local"));
    m.insert(Name::new("role"), Value::Enum(Name::new("OWNER")));
    m.insert(Name::new("isDisabled"), Value::from(false));
    m.insert(Name::new("usageInfo"), Value::Object(usage));
    m
}

fn workspace_settings() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("isDiscoverable"), Value::from(false));
    m
}

fn personal_workspace() -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("uid"), Value::from("ws-owner"));
    m.insert(Name::new("name"), Value::from("Personal"));
    m.insert(Name::new("adminUid"), Value::from("owner"));
    m.insert(
        Name::new("members"),
        Value::List(vec![Value::Object(workspace_member())]),
    );
    m.insert(Name::new("teams"), Value::List(vec![]));
    m.insert(Name::new("openTeams"), Value::List(vec![]));
    m.insert(Name::new("billingMetadata"), Value::Object(billing_metadata()));
    m.insert(Name::new("featureModelChoice"), Value::Object(llms_block()));
    let mut agent_llms = llms_block();
    let available = agent_llms
        .shift_remove(&Name::new("agentMode"))
        .unwrap_or_else(|| Value::Object(IndexMap::new()));
    m.insert(Name::new("availableLlms"), available);
    m.insert(Name::new("hasBillingHistory"), Value::from(false));
    m.insert(Name::new("isEligibleForDiscovery"), Value::from(false));
    m.insert(Name::new("totalRequestsUsedSinceLastRefresh"), Value::from(0));
    m.insert(Name::new("settings"), Value::Object(workspace_settings()));
    m.insert(Name::new("bonusGrants"), Value::List(vec![]));
    m.insert(Name::new("pendingEmailInvites"), Value::List(vec![]));
    m.insert(Name::new("inviteLinkDomainRestrictions"), Value::List(vec![]));
    m
}

fn available_harnesses() -> IndexMap<Name, Value> {
    let mut info = IndexMap::new();
    info.insert(Name::new("harness"), Value::Enum(Name::new("OZ")));
    info.insert(Name::new("displayName"), Value::from("Oz"));
    info.insert(Name::new("enabled"), Value::from(true));
    info.insert(Name::new("availableModels"), Value::List(vec![]));
    info.insert(Name::new("piVersion"), Value::Null);
    info.insert(Name::new("piProviders"), Value::Null);
    let mut m = IndexMap::new();
    m.insert(Name::new("harnesses"), Value::List(vec![Value::Object(info)]));
    m
}

pub fn embedded_user_body() -> IndexMap<Name, Value> {
    let mut profile = IndexMap::new();
    profile.insert(Name::new("uid"), Value::from("owner"));
    profile.insert(Name::new("displayName"), Value::from("Owner"));
    profile.insert(Name::new("email"), Value::from("owner@embedded.local"));
    profile.insert(Name::new("needsSsoLink"), Value::from(false));
    profile.insert(Name::new("photoUrl"), Value::Null);

    let mut user = IndexMap::new();
    user.insert(Name::new("profile"), Value::Object(profile));
    user.insert(Name::new("llms"), Value::Object(llms_block()));
    user.insert(Name::new("isOnboarded"), Value::from(true));
    user.insert(Name::new("isOnWorkDomain"), Value::from(false));
    user.insert(Name::new("globalSkills"), Value::List(vec![]));
    user.insert(Name::new("experiments"), Value::List(vec![]));
    user.insert(Name::new("anonymousUserInfo"), Value::Null);
    user.insert(
        Name::new("aiCreditAvailability"),
        Value::Object(ai_credit_availability()),
    );
    user.insert(
        Name::new("billingMetadata"),
        Value::Object(billing_metadata()),
    );
    user.insert(
        Name::new("workspaces"),
        Value::List(vec![Value::Object(personal_workspace())]),
    );
    user.insert(
        Name::new("availableHarnesses"),
        Value::Object(available_harnesses()),
    );
    user.insert(Name::new("blocks"), Value::List(vec![]));
    user.insert(Name::new("bonusGrants"), Value::List(vec![]));
    user.insert(Name::new("discoverableTeams"), Value::List(vec![]));
    user.insert(Name::new("discoverableWorkspaces"), Value::List(vec![]));
    user.insert(Name::new("completedOzWebappFtue"), Value::from(true));
    user.insert(Name::new("chatgptConnection"), Value::Null);
    let mut settings = IndexMap::new();
    settings.insert(Name::new("isCloudConversationStorageEnabled"), Value::from(true));
    settings.insert(Name::new("isCrashReportingEnabled"), Value::from(true));
    settings.insert(Name::new("isTelemetryEnabled"), Value::from(false));
    user.insert(Name::new("settings"), Value::Object(settings));
    user
}

pub fn user_output() -> Result<Value, async_graphql::Error> {
    let mut out = IndexMap::new();
    out.insert(Name::new("__typename"), Value::from("UserOutput"));
    out.insert(Name::new("principalType"), Value::Enum(Name::new("USER")));
    out.insert(Name::new("apiKeyOwnerType"), Value::Enum(Name::new("Team")));
    out.insert(
        Name::new("responseContext"),
        Value::Object(response_context()),
    );
    out.insert(Name::new("user"), Value::Object(embedded_user_body()));
    Ok(Value::Object(out))
}

pub fn object_metadata(uid: &str, space: &IndexMap<Name, Value>) -> IndexMap<Name, Value> {
    let mut m = IndexMap::new();
    m.insert(Name::new("uid"), Value::from(uid));
    m.insert(Name::new("creatorUid"), Value::from("owner"));
    m.insert(Name::new("isWelcomeObject"), Value::from(false));
    m.insert(Name::new("metadataLastUpdatedTs"), Value::from(EPOCH));
    m.insert(Name::new("revisionTs"), Value::from(EPOCH));
    m.insert(Name::new("parent"), Value::Object(space.clone()));
    m
}

pub fn object_permissions(space: &IndexMap<Name, Value>) -> IndexMap<Name, Value> {
    let mut p = IndexMap::new();
    p.insert(Name::new("guests"), Value::List(vec![]));
    p.insert(Name::new("lastUpdatedTs"), Value::from(EPOCH));
    p.insert(Name::new("space"), Value::Object(space.clone()));
    p
}

pub fn updated_cloud_objects() -> Result<Value, async_graphql::Error> {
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
        o.insert(
            Name::new("metadata"),
            Value::Object(object_metadata(&e.uid, &space)),
        );
        o.insert(
            Name::new("permissions"),
            Value::Object(object_permissions(&space)),
        );
        objects.push(Value::Object(o));
    }
    let mut out = IndexMap::new();
    out.insert(
        Name::new("__typename"),
        Value::from("UpdatedCloudObjectsOutput"),
    );
    out.insert(Name::new("genericStringObjects"), Value::List(objects));
    crate::drive_store::append_drive_objects(&mut out);
    let mut deleted = IndexMap::new();
    deleted.insert(Name::new("folderUids"), Value::List(vec![]));
    deleted.insert(Name::new("genericStringObjectUids"), Value::List(vec![]));
    deleted.insert(Name::new("notebookUids"), Value::List(vec![]));
    deleted.insert(Name::new("workflowUids"), Value::List(vec![]));
    out.insert(Name::new("deletedObjectUids"), Value::Object(deleted));
    out.insert(
        Name::new("responseContext"),
        Value::Object(response_context()),
    );
    Ok(Value::Object(out))
}

pub fn get_cloud_environments() -> Result<Value, async_graphql::Error> {
    let space = space_owner();
    let mut envs = Vec::new();
    for e in environments::environments() {
        let mut cfg = IndexMap::new();
        cfg.insert(Name::new("name"), Value::from(e.name.clone()));
        cfg.insert(
            Name::new("githubRepos"),
            Value::List(vec![Value::Object({
                let mut g = IndexMap::new();
                g.insert(Name::new("owner"), Value::from(e.owner.clone()));
                g.insert(Name::new("repo"), Value::from(e.repo.clone()));
                g
            })]),
        );
        cfg.insert(Name::new("dockerImage"), Value::from("warpdev/dev:latest"));
        cfg.insert(Name::new("setupCommands"), Value::List(vec![]));
        cfg.insert(Name::new("__typename"), Value::from("CloudEnvironmentConfig"));
        let mut ce = IndexMap::new();
        ce.insert(Name::new("__typename"), Value::from("CloudEnvironment"));
        ce.insert(Name::new("uid"), Value::from(e.uid.clone()));
        ce.insert(Name::new("config"), Value::Object(cfg));
        ce.insert(Name::new("scope"), Value::Object(space.clone()));
        ce.insert(Name::new("setupFailed"), Value::from(false));
        ce.insert(Name::new("lastUpdated"), Value::from(EPOCH));
        ce.insert(Name::new("creator"), Value::Null);
        ce.insert(Name::new("lastEditor"), Value::Null);
        ce.insert(Name::new("lastTaskCreated"), Value::Null);
        ce.insert(Name::new("lastTaskRunTimestamp"), Value::Null);
        envs.push(Value::Object(ce));
    }
    let mut out = IndexMap::new();
    out.insert(
        Name::new("__typename"),
        Value::from("GetCloudEnvironmentsOutput"),
    );
    out.insert(Name::new("cloudEnvironments"), Value::List(envs));
    out.insert(
        Name::new("responseContext"),
        Value::Object(response_context()),
    );
    Ok(Value::Object(out))
}