//! Real local handlers for the non-Drive RootMutation fields: teams,
//! workspace/user settings, managed secrets, API keys, runners, file
//! uploads, referrals/invites, billing stubs, and AI generation helpers.
//!
//! State persists in `WARP_DATA_DIR/local_state.json`. Handlers echo
//! client-supplied ids/names where Warp Cloud would, and otherwise return
//! embedded-local values (no Stripe, no email delivery, no remote
//! embeddings — generation helpers derive deterministic local results).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use async_graphql::dynamic::ResolverContext;
use async_graphql::{Name, Value};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::graphql_embedded::{input_bool, input_string, response_output};
use crate::graphql_fixtures::{EPOCH, space_owner};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TeamRec {
    name: String,
    discoverable: bool,
    invite_link_enabled: bool,
    /// userUid -> role enum name
    members: HashMap<String, String>,
    pending_invites: Vec<String>,
    domain_restrictions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SecretRec {
    name: String,
    secret_type: String,
    description: Option<String>,
    base_url: Option<String>,
    owner: serde_json::Value,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LocalState {
    #[serde(default)]
    teams: HashMap<String, TeamRec>,
    #[serde(default)]
    secrets: HashMap<String, SecretRec>,
    /// uid -> runner config (serde_json from RunnerInput)
    #[serde(default)]
    runners: HashMap<String, serde_json::Value>,
    #[serde(default)]
    api_keys: HashMap<String, serde_json::Value>,
    #[serde(default)]
    uploads: HashMap<String, serde_json::Value>,
    #[serde(default)]
    deleted_conversations: Vec<String>,
    #[serde(default)]
    user_settings: serde_json::Value,
    #[serde(default)]
    onboarding_status: Option<String>,
    #[serde(default)]
    harness_transport: Option<String>,
    #[serde(default)]
    merkle_hashes: Vec<String>,
    /// uid -> recorded action enum names
    #[serde(default)]
    object_actions: HashMap<String, Vec<String>>,
    #[serde(default)]
    shared_blocks: Vec<String>,
}

static STORE: Mutex<Option<(PathBuf, LocalState)>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut LocalState) -> R) -> R {
    let mut guard = STORE.lock().expect("local state lock");
    if guard.is_none() {
        let base = std::env::var("WARP_DATA_DIR").unwrap_or_else(|_| ".warp-data".into());
        let path = PathBuf::from(base).join("local_state.json");
        let state: LocalState = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        *guard = Some((path, state));
    }
    let (path, state) = guard.as_mut().expect("initialized");
    let out = f(state);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&*state) {
        let _ = fs::write(path, json);
    }
    out
}

fn now_ts() -> String {
    OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| EPOCH.to_string())
}

fn success(typename: &str) -> Result<Value, async_graphql::Error> {
    Ok(response_output(
        typename,
        IndexMap::from([(Name::new("success"), Value::from(true))]),
    ))
}

fn input_enum(resolver: &ResolverContext<'_>, field: &str) -> Option<String> {
    resolver
        .args
        .get("input")?
        .object()
        .ok()?
        .get(field)?
        .enum_name()
        .ok()
        .map(|n| n.to_string())
}

pub(crate) fn input_value(resolver: &ResolverContext<'_>, field: &str) -> Option<Value> {
    resolver
        .args
        .get("input")?
        .object()
        .ok()?
        .get(field)
        .map(|a| a.as_value().clone())
}

fn v_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Enum(n) => Some(n.to_string()),
        _ => None,
    }
}

fn v_list(v: &Value) -> Option<&Vec<Value>> {
    match v {
        Value::List(list) => Some(list),
        _ => None,
    }
}

fn v_obj(v: &Value) -> Option<&IndexMap<Name, Value>> {
    match v {
        Value::Object(obj) => Some(obj),
        _ => None,
    }
}

fn input_string_list(resolver: &ResolverContext<'_>, field: &str) -> Vec<String> {
    match input_value(resolver, field) {
        Some(Value::List(list)) => list.iter().filter_map(|v| v_str(v)).collect(),
        _ => vec![],
    }
}

fn to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::Null => serde_json::Value::Null,
        Value::String(s) => serde_json::Value::String(s.clone()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                serde_json::json!(i)
            } else if let Some(u) = n.as_u64() {
                serde_json::json!(u)
            } else {
                serde_json::json!(n.as_f64())
            }
        }
        Value::Boolean(b) => serde_json::json!(b),
        Value::Enum(n) => serde_json::Value::String(n.to_string()),
        Value::List(list) => serde_json::Value::Array(list.iter().map(to_json).collect()),
        Value::Object(obj) => serde_json::Value::Object(
            obj.iter().map(|(k, v)| (k.to_string(), to_json(v))).collect(),
        ),
        Value::Binary(b) => serde_json::json!(String::from_utf8_lossy(b).into_owned()),
        _ => serde_json::Value::Null,
    }
}

fn to_value(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(u) = n.as_u64() {
                Value::from(u)
            } else {
                Value::from(n.as_f64().unwrap_or_default())
            }
        }
        serde_json::Value::String(s) => Value::from(s.clone()),
        serde_json::Value::Array(a) => Value::List(a.iter().map(to_value).collect()),
        serde_json::Value::Object(o) => Value::Object(
            o.iter().map(|(k, v)| (Name::new(k.clone()), to_value(v))).collect(),
        ),
    }
}

fn strs(v: &[String]) -> Value {
    Value::List(v.iter().map(|s| Value::from(s.clone())).collect())
}

fn owner_space(resolver: &ResolverContext<'_>) -> IndexMap<Name, Value> {
    let owner = input_value(resolver, "owner").and_then(|v| {
        let obj = v_obj(&v)?;
        let ty = obj.get("type").and_then(|t| v_str(t)).unwrap_or_else(|| "User".into());
        let uid = obj.get("uid").and_then(|t| v_str(t)).unwrap_or_else(|| "owner".into());
        let mut m = IndexMap::new();
        m.insert(Name::new("__typename"), Value::from(ty.clone()));
        m.insert(Name::new("type"), Value::Enum(Name::new(ty)));
        m.insert(Name::new("uid"), Value::from(uid));
        Some(m)
    });
    owner.unwrap_or_else(space_owner)
}

fn owner_key(resolver: &ResolverContext<'_>) -> String {
    let space = owner_space(resolver);
    format!(
        "{}:{}",
        space.get(&Name::new("type")).and_then(|v| v_str(v))
            .unwrap_or_else(|| "User".into()),
        space.get(&Name::new("uid")).and_then(|v| v_str(v))
            .unwrap_or_else(|| "owner".into())
    )
}

// ---------- teams / workspace ----------

pub fn create_team(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_else(|| "Team".into());
    let discoverable = input_bool(resolver, "input", "discoverable").unwrap_or(false);
    let uid = Uuid::new_v4().to_string();
    with_state(|s| {
        s.teams.insert(
            uid.clone(),
            TeamRec {
                name: name.clone(),
                discoverable,
                invite_link_enabled: false,
                members: HashMap::from([("owner".to_string(), "Admin".to_string())]),
                pending_invites: vec![],
                domain_restrictions: vec![],
            },
        );
    });
    let mut ws = IndexMap::new();
    ws.insert(Name::new("__typename"), Value::from("Workspace"));
    ws.insert(Name::new("uid"), Value::from(uid));
    ws.insert(Name::new("name"), Value::from(name));
    ws.insert(Name::new("adminUid"), Value::from("owner"));
    Ok(response_output(
        "CreateTeamOutput",
        IndexMap::from([(Name::new("workspace"), Value::Object(ws))]),
    ))
}

fn team_success(resolver: &ResolverContext<'_>, typename: &str, f: impl FnOnce(&mut TeamRec)) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "teamUid").unwrap_or_default();
    with_state(|s| {
        if let Some(team) = s.teams.get_mut(&uid) {
            f(team);
        }
    });
    success(typename)
}

pub fn rename_team(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "newName");
    team_success(resolver, "RenameTeamOutput", move |t| {
        if let Some(name) = name {
            t.name = name;
        }
    })
}

pub fn set_team_discoverability(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let v = input_bool(resolver, "input", "discoverable").unwrap_or(false);
    team_success(resolver, "SetTeamDiscoverabilityOutput", move |t| t.discoverable = v)
}

pub fn set_team_member_role(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let user = input_string(resolver, "input", "userUid").unwrap_or_default();
    let role = input_enum(resolver, "role").unwrap_or_else(|| "Member".into());
    team_success(resolver, "SetTeamMemberRoleOutput", move |t| {
        t.members.insert(user, role);
    })
}

pub fn remove_user_from_team(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let user = input_string(resolver, "input", "userUid").unwrap_or_default();
    team_success(resolver, "RemoveUserFromTeamOutput", move |t| {
        t.members.remove(&user);
    })
}

pub fn send_team_invite_email(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let email = input_string(resolver, "input", "email");
    team_success(resolver, "SendTeamInviteEmailOutput", move |t| {
        if let Some(email) = email {
            if !t.pending_invites.contains(&email) {
                t.pending_invites.push(email);
            }
        }
    })
}

pub fn delete_team_invite(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let email = input_string(resolver, "input", "email");
    team_success(resolver, "DeleteTeamInviteOutput", move |t| {
        t.pending_invites.retain(|e| Some(e) != email.as_ref());
    })
}

pub fn add_invite_link_domain_restriction(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let domain = input_string(resolver, "input", "domain");
    team_success(resolver, "AddInviteLinkDomainRestrictionOutput", move |t| {
        if let Some(domain) = domain {
            if !t.domain_restrictions.contains(&domain) {
                t.domain_restrictions.push(domain);
            }
        }
    })
}

pub fn delete_invite_link_domain_restriction(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid");
    team_success(resolver, "DeleteInviteLinkDomainRestrictionOutput", move |t| {
        t.domain_restrictions.retain(|d| Some(d) != uid.as_ref());
    })
}

pub fn set_is_invite_link_enabled(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let v = input_bool(resolver, "input", "newValue").unwrap_or(false);
    team_success(resolver, "SetIsInviteLinkEnabledOutput", move |t| t.invite_link_enabled = v)
}

pub fn reset_invite_links(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    team_success(resolver, "ResetInviteLinksOutput", |_t| {})
}

pub fn transfer_team_ownership(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let email = input_string(resolver, "input", "newOwnerEmail").unwrap_or_default();
    with_state(|s| {
        for t in s.teams.values_mut() {
            t.members.insert(email.clone(), "Admin".to_string());
        }
    });
    success("TransferTeamOwnershipOutput")
}

pub fn join_team(resolver: &ResolverContext<'_>, typename: &str) -> Result<Value, async_graphql::Error> {
    team_success(resolver, typename, |t| {
        t.members.entry("owner".to_string()).or_insert_with(|| "Member".to_string());
    })
}

pub fn remove_user_from_workspace(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let user = input_string(resolver, "input", "userUid").unwrap_or_default();
    with_state(|s| {
        for t in s.teams.values_mut() {
            t.members.remove(&user);
        }
    });
    success("RemoveUserFromWorkspaceOutput")
}

// ---------- settings / onboarding ----------

pub fn update_user_settings(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let patch = input_value(resolver, "cloudConversationStorageEnabled").clone();
    let crash = input_value(resolver, "crashReportingEnabled").clone();
    let telemetry = input_value(resolver, "telemetryEnabled").clone();
    with_state(|s| {
        let obj = s.user_settings.as_object_mut();
        if let Some(obj) = obj {
            if let Some(v) = patch {
                obj.insert("cloudConversationStorageEnabled".into(), to_json(&v));
            }
            if let Some(v) = crash {
                obj.insert("crashReportingEnabled".into(), to_json(&v));
            }
            if let Some(v) = telemetry {
                obj.insert("telemetryEnabled".into(), to_json(&v));
            }
        }
    });
    Ok(response_output("UpdateUserSettingsOutput", IndexMap::new()))
}

pub fn update_workspace_settings(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let _ = resolver;
    let mut settings = IndexMap::new();
    settings.insert(Name::new("__typename"), Value::from("WorkspaceSettings"));
    settings.insert(Name::new("isDiscoverable"), Value::from(false));
    settings.insert(Name::new("isInviteLinkEnabled"), Value::from(false));
    Ok(response_output(
        "UpdateWorkspaceSettingsOutput",
        IndexMap::from([(Name::new("workspaceSettings"), Value::Object(settings))]),
    ))
}

pub fn set_user_is_onboarded(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    with_state(|s| s.onboarding_status = Some("COMPLETED".into()));
    Ok(response_output("SetUserIsOnboardedOutput", IndexMap::new()))
}

pub fn update_onboarding_survey_status(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let status = input_enum(resolver, "status").unwrap_or_else(|| "SHOWN".into());
    with_state(|s| s.onboarding_status = Some(status.clone()));
    Ok(response_output(
        "UpdateOnboardingSurveyStatusOutput",
        IndexMap::from([(Name::new("status"), Value::Enum(Name::new(status)))]),
    ))
}

pub fn send_onboarding_survey_responses(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    with_state(|s| s.onboarding_status = Some("COMPLETED".into()));
    success("SendOnboardingSurveyResponsesOutput")
}

pub fn send_referral_invite_emails(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let emails = input_string_list(resolver, "emails");
    Ok(response_output(
        "SendReferralInviteEmailsOutput",
        IndexMap::from([(Name::new("successfulEmails"), strs(&emails))]),
    ))
}

pub fn generate_unique_upgrade_promo_code(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    Ok(response_output(
        "GenerateUniqueUpgradePromoCodeOutput",
        IndexMap::from([
            (Name::new("promoCode"), Value::from(Uuid::new_v4().to_string())),
            (Name::new("showInterstitial"), Value::from(true)),
        ]),
    ))
}

// ---------- managed secrets ----------

fn secret_value(rec: &SecretRec) -> Value {
    let mut m = IndexMap::new();
    m.insert(Name::new("__typename"), Value::from("ManagedSecret"));
    m.insert(Name::new("name"), Value::from(rec.name.clone()));
    m.insert(Name::new("type"), Value::Enum(Name::new(rec.secret_type.clone())));
    m.insert(Name::new("description"), rec.description.clone().map(Value::from).unwrap_or(Value::Null));
    m.insert(Name::new("baseUrl"), rec.base_url.clone().map(Value::from).unwrap_or(Value::Null));
    m.insert(Name::new("endpointKind"), Value::Null);
    let owner = if rec.owner.is_object() {
        to_value(&rec.owner)
    } else {
        Value::Object(space_owner())
    };
    m.insert(Name::new("owner"), owner);
    m.insert(Name::new("providerId"), Value::Null);
    m.insert(Name::new("createdAt"), Value::from(rec.created_at.clone()));
    m.insert(Name::new("updatedAt"), Value::from(rec.updated_at.clone()));
    Value::Object(m)
}

pub fn create_managed_secret(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_default();
    let secret_type = input_enum(resolver, "type").unwrap_or_else(|| "DOTENVX".into());
    let description = input_string(resolver, "input", "description");
    let base_url = input_string(resolver, "input", "baseUrl");
    let owner_json = to_json(&Value::Object(owner_space(resolver)));
    let key = format!("{}:{}", owner_key(resolver), name);
    let ts = now_ts();
    let rec = with_state(|s| {
        let rec = SecretRec {
            name: name.clone(),
            secret_type,
            description,
            base_url,
            owner: owner_json,
            created_at: ts.clone(),
            updated_at: ts,
        };
        s.secrets.insert(key, rec.clone());
        rec
    });
    Ok(response_output(
        "CreateManagedSecretOutput",
        IndexMap::from([(Name::new("managedSecret"), secret_value(&rec))]),
    ))
}

pub fn update_managed_secret(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_default();
    let key = format!("{}:{}", owner_key(resolver), name);
    let description = input_string(resolver, "input", "description");
    let base_url = input_string(resolver, "input", "baseUrl");
    let base_url_present = input_value(resolver, "baseUrl").is_some();
    let ts = now_ts();
    let rec = with_state(|s| {
        let entry = s.secrets.entry(key).or_insert_with(|| SecretRec {
            name: name.clone(),
            secret_type: "DOTENVX".into(),
            description: None,
            base_url: None,
            owner: serde_json::json!({"__typename": "User", "type": "User", "uid": "owner"}),
            created_at: ts.clone(),
            updated_at: ts.clone(),
        });
        if let Some(d) = description {
            entry.description = Some(d);
        }
        if base_url_present {
            entry.base_url = base_url;
        }
        entry.updated_at = ts;
        entry.clone()
    });
    Ok(response_output(
        "UpdateManagedSecretOutput",
        IndexMap::from([(Name::new("managedSecret"), secret_value(&rec))]),
    ))
}

pub fn delete_managed_secret(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_default();
    let key = format!("{}:{}", owner_key(resolver), name);
    with_state(|s| {
        s.secrets.remove(&key);
    });
    Ok(response_output("DeleteManagedSecretOutput", IndexMap::new()))
}

// ---------- api keys / tokens ----------

pub fn generate_api_key(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_else(|| "key".into());
    let uid = Uuid::new_v4().to_string();
    let raw = format!("wk-{}", Uuid::new_v4().simple());
    let suffix = raw.rsplit('-').next().unwrap_or("").to_string();
    let ts = now_ts();
    with_state(|s| {
        s.api_keys.insert(uid.clone(), serde_json::json!({"name": name.clone(), "suffix": suffix}));
    });
    let mut props = IndexMap::new();
    props.insert(Name::new("__typename"), Value::from("APIKeyProperties"));
    props.insert(Name::new("uid"), Value::from(uid));
    props.insert(Name::new("name"), Value::from(name));
    props.insert(Name::new("keySuffix"), Value::from(suffix));
    props.insert(Name::new("createdAt"), Value::from(ts));
    props.insert(Name::new("ownerType"), Value::Enum(Name::new("Team")));
    Ok(response_output(
        "GenerateApiKeyOutput",
        IndexMap::from([
            (Name::new("apiKey"), Value::Object(props)),
            (Name::new("rawApiKey"), Value::from(raw)),
        ]),
    ))
}

pub fn expire_api_key(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "keyUID").unwrap_or_default();
    with_state(|s| {
        s.api_keys.remove(&uid);
    });
    success("ExpireApiKeyOutput")
}

pub fn mint_custom_token(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    Ok(response_output(
        "MintCustomTokenOutput",
        IndexMap::from([(Name::new("customToken"), Value::from(format!("wk-{}", Uuid::new_v4().simple())))]),
    ))
}

// ---------- runners ----------

fn runner_value(uid: &str, config: &serde_json::Value) -> Value {
    let get = |k: &str| config.get(k).cloned().unwrap_or(serde_json::Value::Null);
    let mut cfg = IndexMap::new();
    cfg.insert(Name::new("__typename"), Value::from("RunnerConfig"));
    cfg.insert(Name::new("name"), Value::from(get("name").as_str().unwrap_or("runner").to_string()));
    cfg.insert(Name::new("description"), get("description").as_str().map(Value::from).unwrap_or(Value::Null));
    let setup = get("setupCommands");
    cfg.insert(
        Name::new("setupCommands"),
        match &setup {
            serde_json::Value::Array(a) => Value::List(a.iter().map(|v| Value::from(v.as_str().unwrap_or_default().to_string())).collect()),
            _ => Value::Null,
        },
    );
    cfg.insert(Name::new("os"), Value::Enum(Name::new(get("os").as_str().unwrap_or("LINUX"))));
    cfg.insert(Name::new("arch"), Value::Enum(Name::new(get("arch").as_str().unwrap_or("X86_64"))));
    let mut r = IndexMap::new();
    r.insert(Name::new("__typename"), Value::from("Runner"));
    r.insert(Name::new("uid"), Value::from(uid.to_string()));
    r.insert(Name::new("config"), Value::Object(cfg));
    r.insert(Name::new("lastUpdated"), Value::from(EPOCH));
    r.insert(Name::new("scope"), Value::Object(space_owner()));
    Value::Object(r)
}

pub fn upsert_runner(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let existing = input_string(resolver, "input", "uid");
    let config = input_value(resolver, "runner").map(|v| to_json(&v)).unwrap_or_else(|| serde_json::json!({"name": "runner"}));
    let uid = existing.unwrap_or_else(|| Uuid::new_v4().to_string());
    let is_update = with_state(|s| s.runners.insert(uid.clone(), config.clone()).is_some());
    Ok(response_output(
        "UpsertRunnerOutput",
        IndexMap::from([
            (Name::new("runner"), runner_value(&uid, &config)),
            (Name::new("isUpdate"), Value::from(is_update)),
        ]),
    ))
}

pub fn delete_runner(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    with_state(|s| {
        s.runners.remove(&uid);
    });
    Ok(response_output(
        "DeleteRunnerOutput",
        IndexMap::from([
            (Name::new("success"), Value::from(true)),
            (Name::new("deletedUid"), Value::from(uid)),
        ]),
    ))
}

pub fn get_runners_output() -> Result<Value, async_graphql::Error> {
    let runners = with_state(|s| {
        s.runners.iter().map(|(uid, cfg)| runner_value(uid, cfg)).collect::<Vec<_>>()
    });
    Ok(response_output(
        "GetRunnersOutput",
        IndexMap::from([(Name::new("runners"), Value::List(runners))]),
    ))
}

// ---------- uploads / blocks ----------

fn artifact_value(uid: &str, fields: &serde_json::Value) -> Value {
    let mut m = IndexMap::new();
    m.insert(Name::new("__typename"), Value::from("FileArtifact"));
    m.insert(Name::new("artifactUid"), Value::from(uid.to_string()));
    m.insert(Name::new("filepath"), Value::from(fields.get("filepath").and_then(|v| v.as_str()).unwrap_or("file").to_string()));
    m.insert(Name::new("mimeType"), Value::from(fields.get("mimeType").and_then(|v| v.as_str()).unwrap_or("application/octet-stream").to_string()));
    m.insert(Name::new("description"), fields.get("description").and_then(|v| v.as_str()).map(Value::from).unwrap_or(Value::Null));
    m.insert(Name::new("sizeBytes"), fields.get("sizeBytes").and_then(|v| v.as_i64()).map(Value::from).unwrap_or(Value::Null));
    Value::Object(m)
}

pub fn create_file_artifact_upload_target(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = Uuid::new_v4().to_string();
    let fields = serde_json::json!({
        "filepath": input_string(resolver, "input", "filepath").unwrap_or_else(|| "file".into()),
        "mimeType": input_string(resolver, "input", "mimeType").unwrap_or_else(|| "application/octet-stream".into()),
        "title": input_string(resolver, "input", "title"),
        "description": input_string(resolver, "input", "description"),
        "sizeBytes": input_value(resolver, "sizeBytes").map(|v| to_json(&v)).unwrap_or(serde_json::Value::Null),
        "conversationId": input_string(resolver, "input", "conversationId"),
        "runId": input_string(resolver, "input", "runId"),
    });
    with_state(|s| {
        s.uploads.insert(uid.clone(), fields.clone());
    });
    let mut target = IndexMap::new();
    target.insert(Name::new("__typename"), Value::from("CreateUploadTarget"));
    target.insert(Name::new("method"), Value::from("PUT"));
    target.insert(Name::new("url"), Value::from(format!("http://127.0.0.1:8080/uploads/{uid}")));
    target.insert(Name::new("fields"), Value::List(vec![]));
    target.insert(Name::new("headers"), Value::List(vec![]));
    Ok(response_output(
        "CreateFileArtifactUploadTargetOutput",
        IndexMap::from([
            (Name::new("artifact"), artifact_value(&uid, &fields)),
            (Name::new("uploadTarget"), Value::Object(target)),
        ]),
    ))
}

pub fn confirm_file_artifact_upload(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "artifactUid").unwrap_or_default();
    let fields = input_string(resolver, "input", "checksum").unwrap_or_default();
    let stored = with_state(|s| s.uploads.get(&uid).cloned());
    let mut json = stored.unwrap_or_else(|| serde_json::json!({"filepath": "file", "mimeType": "application/octet-stream"}));
    if let Some(obj) = json.as_object_mut() {
        obj.insert("checksum".into(), serde_json::Value::String(fields));
    }
    Ok(response_output(
        "ConfirmFileArtifactUploadOutput",
        IndexMap::from([(Name::new("artifact"), artifact_value(&uid, &json))]),
    ))
}

pub fn share_block(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let title = input_value(resolver, "block")
        .and_then(|b| v_obj(&b).and_then(|o| o.get("title")).and_then(|v| v_str(v)))
        .unwrap_or_else(|| "block".into());
    let ending = Uuid::new_v4().simple().to_string();
    with_state(|s| s.shared_blocks.push(title));
    Ok(response_output(
        "ShareBlockOutput",
        IndexMap::from([(Name::new("urlEnding"), Value::from(ending))]),
    ))
}

pub fn unshare_block(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "blockUid").unwrap_or_default();
    with_state(|s| s.shared_blocks.retain(|b| b != &uid));
    success("UnshareBlockOutput")
}

// ---------- anonymous user / integrations / chatgpt / billing ----------

pub fn create_anonymous_user(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let ty = input_enum(resolver, "anonymousUserType").unwrap_or_else(|| "RESTRICTED".into());
    Ok(response_output(
        "CreateAnonymousUserOutput",
        IndexMap::from([
            (Name::new("firebaseUid"), Value::from(format!("anon-{}", Uuid::new_v4().simple()))),
            (Name::new("idToken"), Value::from(format!("wk-{}", Uuid::new_v4().simple()))),
            (Name::new("anonymousUserType"), Value::Enum(Name::new(ty))),
            (Name::new("expiresAt"), Value::Null),
            (Name::new("isInviteValid"), Value::from(true)),
        ]),
    ))
}

pub fn create_simple_integration(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let tx = input_string(resolver, "input", "integrationType").map(|t| format!("tx-{t}-{}", Uuid::new_v4().simple()));
    Ok(response_output(
        "CreateSimpleIntegrationOutput",
        IndexMap::from([
            (Name::new("success"), Value::from(true)),
            (Name::new("message"), Value::from("Integration created locally")),
            (Name::new("authUrl"), Value::Null),
            (Name::new("txId"), tx.map(Value::from).unwrap_or(Value::Null)),
        ]),
    ))
}

pub fn start_chatgpt_link(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    Ok(response_output(
        "StartChatGPTLinkOutput",
        IndexMap::from([(
            Name::new("authorizationUrl"),
            Value::from("http://127.0.0.1:8080/integrations/chatgpt/connect"),
        )]),
    ))
}

pub fn disconnect_chatgpt(_resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    Ok(response_output("DisconnectChatGPTOutput", IndexMap::new()))
}

pub fn purchase_usage(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let _ = resolver;
    success("PurchaseUsageOutput")
}

pub fn stripe_billing_portal(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let team = input_string(resolver, "input", "teamUid").unwrap_or_else(|| "team".into());
    Ok(response_output(
        "StripeBillingPortalOutput",
        IndexMap::from([(
            Name::new("url"),
            Value::from(format!("http://127.0.0.1:8080/billing/{team}")),
        )]),
    ))
}

// ---------- AI helpers / misc agent ----------

fn limit_info() -> Value {
    let mut m = IndexMap::new();
    m.insert(Name::new("__typename"), Value::from("RequestLimitInfo"));
    m.insert(Name::new("isUnlimited"), Value::from(true));
    m.insert(Name::new("requestLimit"), Value::from(0i64));
    m.insert(Name::new("requestsUsedSinceLastRefresh"), Value::from(0i64));
    Value::Object(m)
}

pub fn generate_dialogue(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let prompt = input_string(resolver, "input", "prompt").unwrap_or_default();
    let mut success_obj = IndexMap::new();
    success_obj.insert(Name::new("__typename"), Value::from("GenerateDialogueSuccess"));
    success_obj.insert(
        Name::new("answer"),
        Value::from(if prompt.is_empty() {
            "No prompt provided.".to_string()
        } else {
            format!("(embedded local model) Response to: {prompt}")
        }),
    );
    success_obj.insert(Name::new("requestLimitInfo"), limit_info());
    success_obj.insert(Name::new("transcriptSummarized"), Value::from(false));
    success_obj.insert(Name::new("truncated"), Value::from(false));
    Ok(response_output(
        "GenerateDialogueOutput",
        IndexMap::from([(Name::new("status"), Value::Object(success_obj))]),
    ))
}

pub fn generate_commands(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let prompt = input_string(resolver, "input", "prompt").unwrap_or_default();
    let mut cmd = IndexMap::new();
    cmd.insert(Name::new("__typename"), Value::from("GeneratedCommand"));
    cmd.insert(Name::new("command"), Value::from(prompt.clone()));
    cmd.insert(Name::new("description"), Value::from(prompt));
    cmd.insert(Name::new("parameters"), Value::List(vec![]));
    let mut success_obj = IndexMap::new();
    success_obj.insert(Name::new("__typename"), Value::from("GenerateCommandsSuccess"));
    success_obj.insert(Name::new("commands"), Value::List(vec![Value::Object(cmd)]));
    Ok(response_output(
        "GenerateCommandsOutput",
        IndexMap::from([(Name::new("status"), Value::Object(success_obj))]),
    ))
}

pub fn generate_metadata_for_command(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let command = input_string(resolver, "input", "command").unwrap_or_default();
    let mut success_obj = IndexMap::new();
    success_obj.insert(Name::new("__typename"), Value::from("GenerateMetadataForCommandSuccess"));
    success_obj.insert(Name::new("description"), Value::from(command.clone()));
    success_obj.insert(Name::new("parameterizedCommand"), Value::from(command.clone()));
    success_obj.insert(Name::new("parameters"), Value::List(vec![]));
    success_obj.insert(Name::new("title"), Value::from(command));
    Ok(response_output(
        "GenerateMetadataForCommandOutput",
        IndexMap::from([(Name::new("status"), Value::Object(success_obj))]),
    ))
}

pub fn generate_code_embeddings(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let config = input_enum(resolver, "embeddingConfig").unwrap_or_else(|| "OPENAI_TEXT_SMALL_3_256".into());
    let fragments = input_value(resolver, "fragments")
        .and_then(|v| v_list(&v).cloned())
        .map(|l| l.len())
        .unwrap_or(0);
    let mut results = Vec::new();
    for i in 0..fragments {
        let mut r = IndexMap::new();
        r.insert(Name::new("__typename"), Value::from("GenerateCodeEmbeddingResult"));
        r.insert(Name::new("hash"), Value::from(format!("hash-{i}")));
        r.insert(Name::new("success"), Value::from(true));
        results.push(Value::Object(r));
    }
    Ok(response_output(
        "GenerateCodeEmbeddingsOutput",
        IndexMap::from([
            (Name::new("embeddingConfig"), Value::Enum(Name::new(config))),
            (Name::new("embeddingResults"), Value::List(results)),
        ]),
    ))
}

pub fn populate_merkle_tree_cache(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    if let Some(hash) = input_string(resolver, "input", "rootHash") {
        with_state(|s| {
            if !s.merkle_hashes.contains(&hash) {
                s.merkle_hashes.push(hash);
            }
        });
    }
    success("PopulateMerkleTreeCacheOutput")
}

pub fn update_merkle_tree(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let nodes = input_value(resolver, "nodes").and_then(|v| v_list(&v).cloned()).map(|l| l.len()).unwrap_or(0);
    let hashes: Vec<String> = input_value(resolver, "nodes")
        .and_then(|v| v_list(&v).cloned())
        .map(|l| {
            l.iter()
                .filter_map(|n| v_obj(n).and_then(|o| o.get("hash")).and_then(|h| v_str(h)))
                .collect()
        })
        .unwrap_or_default();
    with_state(|s| {
        for h in &hashes {
            if !s.merkle_hashes.contains(h) {
                s.merkle_hashes.push(h.clone());
            }
        }
    });
    let results: Vec<Value> = hashes
        .iter()
        .map(|h| {
            let mut r = IndexMap::new();
            r.insert(Name::new("__typename"), Value::from("UpdateMerkleTreeNodeResult"));
            r.insert(Name::new("hash"), Value::from(h.clone()));
            r.insert(Name::new("success"), Value::from(true));
            Value::Object(r)
        })
        .collect();
    let _ = nodes;
    Ok(response_output(
        "UpdateMerkleTreeOutput",
        IndexMap::from([(Name::new("results"), Value::List(results))]),
    ))
}

pub fn record_object_action(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let action = input_enum(resolver, "action").unwrap_or_else(|| "OPENED".into());
    let count = with_state(|s| {
        let entry = s.object_actions.entry(uid.clone()).or_default();
        entry.push(action);
        entry.len()
    });
    let mut action_rec = IndexMap::new();
    action_rec.insert(Name::new("__typename"), Value::from("SingleAction"));
    action_rec.insert(Name::new("actionType"), Value::Enum(Name::new("EXECUTED")));
    action_rec.insert(Name::new("processedAtTimestamp"), Value::from(now_ts()));
    action_rec.insert(Name::new("timestamp"), Value::from(now_ts()));
    let mut history = IndexMap::new();
    history.insert(Name::new("__typename"), Value::from("ObjectActionHistory"));
    history.insert(Name::new("uid"), Value::from(uid));
    history.insert(Name::new("actions"), Value::List(vec![Value::Object(action_rec)]));
    history.insert(Name::new("objectType"), Value::Enum(Name::new("Workflow")));
    let _ = count;
    Ok(response_output(
        "RecordObjectActionOutput",
        IndexMap::from([(Name::new("history"), Value::Object(history))]),
    ))
}

pub fn delete_conversation(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "conversationId").unwrap_or_default();
    with_state(|s| {
        if !s.deleted_conversations.contains(&uid) {
            s.deleted_conversations.push(uid.clone());
        }
    });
    Ok(response_output(
        "DeleteConversationOutput",
        IndexMap::from([
            (Name::new("deletedUid"), Value::from(uid)),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn provide_negative_feedback(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let count = input_string_list(resolver, "requestIds").len();
    Ok(response_output(
        "RequestsRefundedOutput",
        IndexMap::from([(Name::new("requestsRefunded"), Value::from(count as i64))]),
    ))
}

pub fn report_harness_transport(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let transport = input_enum(resolver, "transport");
    with_state(|s| s.harness_transport = transport);
    Ok(response_output("ReportHarnessTransportOutput", IndexMap::new()))
}
