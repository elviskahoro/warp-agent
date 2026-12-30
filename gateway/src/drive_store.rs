//! Local Warp Drive object persistence for the embedded gateway.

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

use crate::graphql_embedded::{
    input_nested_enum_name, input_nested_string, input_string, response_output,
};
use crate::graphql_fixtures::{EPOCH, object_metadata, object_permissions, space_owner};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct WorkflowRecord {
    data: String,
    revision_ts: String,
    metadata_ts: String,
    #[serde(default)]
    trashed_ts: Option<String>,
    #[serde(default)]
    parent_folder_uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct FolderRecord {
    name: String,
    revision_ts: String,
    metadata_ts: String,
    is_warp_pack: bool,
    #[serde(default)]
    trashed_ts: Option<String>,
    #[serde(default)]
    parent_folder_uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct NotebookRecord {
    data: String,
    title: String,
    ai_document_id: Option<String>,
    revision_ts: String,
    metadata_ts: String,
    #[serde(default)]
    trashed_ts: Option<String>,
    #[serde(default)]
    parent_folder_uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct GenericStringObjectRecord {
    format: String,
    serialized_model: String,
    revision_ts: String,
    metadata_ts: String,
    /// Client id from create input (echoed in create response).
    client_id: Option<String>,
    #[serde(default)]
    trashed_ts: Option<String>,
    #[serde(default)]
    parent_folder_uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GuestRecord {
    email: String,
    access_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DeletedRecord {
    #[serde(default)]
    folder_uids: Vec<String>,
    #[serde(default)]
    generic_string_object_uids: Vec<String>,
    #[serde(default)]
    notebook_uids: Vec<String>,
    #[serde(default)]
    workflow_uids: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DriveSnapshot {
    workflows: HashMap<String, WorkflowRecord>,
    folders: HashMap<String, FolderRecord>,
    notebooks: HashMap<String, NotebookRecord>,
    generic_string_objects: HashMap<String, GenericStringObjectRecord>,
    #[serde(default)]
    deleted: DeletedRecord,
    #[serde(default)]
    object_guests: HashMap<String, Vec<GuestRecord>>,
    #[serde(default)]
    link_permissions: HashMap<String, String>,
    /// uid -> serialized owner space ({type, uid}) after transferOwner mutations.
    #[serde(default)]
    object_owners: HashMap<String, serde_json::Value>,
}

static STORE: Mutex<Option<DriveStore>> = Mutex::new(None);

struct DriveStore {
    path: PathBuf,
    snapshot: DriveSnapshot,
}

impl DriveStore {
    fn global() -> std::sync::MutexGuard<'static, Option<DriveStore>> {
        let mut guard = STORE.lock().expect("drive store lock");
        if guard.is_none() {
            *guard = Some(Self::load_from_disk());
        }
        guard
    }

    fn load_from_disk() -> Self {
        let path = drive_store_path();
        let mut snapshot: DriveSnapshot = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        seed_welcome_objects(&mut snapshot);
        Self { path, snapshot }
    }

    fn persist(&self) -> Result<(), async_graphql::Error> {
        let json = serde_json::to_string_pretty(&self.snapshot)
            .map_err(|e| async_graphql::Error::new(format!("drive store serialize: {e}")))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| async_graphql::Error::new(format!("drive store mkdir: {e}")))?;
        }
        fs::write(&self.path, json)
            .map_err(|e| async_graphql::Error::new(format!("drive store write: {e}")))
    }

    fn now_ts() -> String {
        OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| EPOCH.to_string())
    }
}

pub(crate) const WELCOME_FOLDER_UID: &str = "00000000-0000-4000-8000-000000000001";
pub(crate) const WELCOME_WORKFLOW_UID: &str = "00000000-0000-4000-8000-000000000002";

/// First run only: seed a Welcome folder with an example workflow so Warp
/// Drive isn't empty. Idempotent; user edits/deletes persist afterwards
/// because the snapshot on disk is then non-empty... except a fully emptied
/// store re-seeds on next load — acceptable for the local embedded stack.
fn seed_welcome_objects(snapshot: &mut DriveSnapshot) {
    if !snapshot.folders.is_empty()
        || !snapshot.workflows.is_empty()
        || !snapshot.notebooks.is_empty()
        || !snapshot.generic_string_objects.is_empty()
    {
        return;
    }
    let ts = DriveStore::now_ts();
    snapshot.folders.insert(
        WELCOME_FOLDER_UID.into(),
        FolderRecord {
            name: "Welcome".into(),
            revision_ts: ts.clone(),
            metadata_ts: ts.clone(),
            is_warp_pack: true,
            trashed_ts: None,
            parent_folder_uid: None,
        },
    );
    // Client `Workflow::Command` serde_json shape (cloud_object_models).
    let data = serde_json::json!({
        "name": "list-files",
        "command": "ls -la",
        "tags": [],
        "arguments": [],
        "description": "List all files in the current directory (example workflow).",
        "source_url": null,
        "author": null,
        "author_url": null,
        "shells": [],
        "environment_variables": null,
    })
    .to_string();
    snapshot.workflows.insert(
        WELCOME_WORKFLOW_UID.into(),
        WorkflowRecord {
            data,
            revision_ts: ts.clone(),
            metadata_ts: ts,
            trashed_ts: None,
            parent_folder_uid: Some(WELCOME_FOLDER_UID.into()),
        },
    );
}

fn drive_store_path() -> PathBuf {
    let base = std::env::var("WARP_DATA_DIR").unwrap_or_else(|_| ".warp-data".into());
    PathBuf::from(base).join("drive_objects.json")
}

fn object_metadata_full(
    uid: &str,
    revision_ts: &str,
    metadata_ts: &str,
    trashed_ts: &Option<String>,
    parent_folder_uid: &Option<String>,
) -> IndexMap<Name, Value> {
    let space = space_owner();
    let mut meta = object_metadata(uid, &space);
    meta.insert(Name::new("revisionTs"), Value::from(revision_ts));
    meta.insert(Name::new("metadataLastUpdatedTs"), Value::from(metadata_ts));
    meta.insert(Name::new("currentEditorUid"), Value::from("owner"));
    meta.insert(Name::new("lastEditorUid"), Value::from("owner"));
    meta.insert(
        Name::new("trashedTs"),
        trashed_ts.as_ref().map(|t| Value::from(t.clone())).unwrap_or(Value::Null),
    );
    if let Some(folder) = parent_folder_uid {
        let mut parent = IndexMap::new();
        parent.insert(Name::new("__typename"), Value::from("FolderContainer"));
        parent.insert(Name::new("folderUid"), Value::from(folder.clone()));
        meta.insert(Name::new("parent"), Value::Object(parent));
    }
    meta
}


/// Permissions for an object from the local store (owner override, guests, link sharing).
fn permissions_for(snapshot: &DriveSnapshot, uid: &str) -> IndexMap<Name, Value> {
    let space = snapshot
        .object_owners
        .get(uid)
        .and_then(|v| serde_json::from_value::<IndexMap<Name, Value>>(v.clone()).ok())
        .unwrap_or_else(space_owner);
    let mut p = object_permissions(&space);
    let guests: Vec<Value> = snapshot
        .object_guests
        .get(uid)
        .map(|gs| {
            gs.iter()
                .map(|g| {
                    let mut subj = IndexMap::new();
                    subj.insert(Name::new("__typename"), Value::from("PendingUserGuest"));
                    subj.insert(Name::new("email"), Value::from(g.email.clone()));
                    let mut guest = IndexMap::new();
                    guest.insert(Name::new("__typename"), Value::from("ObjectGuest"));
                    guest.insert(Name::new("accessLevel"), Value::Enum(Name::new(g.access_level.clone())));
                    guest.insert(Name::new("source"), Value::Null);
                    guest.insert(Name::new("subject"), Value::Object(subj));
                    Value::Object(guest)
                })
                .collect()
        })
        .unwrap_or_default();
    p.insert(Name::new("guests"), Value::List(guests));
    if let Some(level) = snapshot.link_permissions.get(uid) {
        let mut link = IndexMap::new();
        link.insert(Name::new("accessLevel"), Value::Enum(Name::new(level.clone())));
        link.insert(Name::new("source"), Value::Null);
        p.insert(Name::new("anyoneLinkSharing"), Value::Object(link));
    }
    p
}

fn default_permissions() -> IndexMap<Name, Value> {
    object_permissions(&space_owner())
}

fn workflow_value(uid: &str, perms: &IndexMap<Name, Value>, record: &WorkflowRecord) -> Value {
    let mut workflow = IndexMap::new();
    workflow.insert(Name::new("__typename"), Value::from("Workflow"));
    workflow.insert(Name::new("data"), Value::from(record.data.clone()));
    workflow.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(uid, &record.revision_ts, &record.metadata_ts, &record.trashed_ts, &record.parent_folder_uid)),
    );
    workflow.insert(
        Name::new("permissions"),
        Value::Object(perms.clone()),
    );
    Value::Object(workflow)
}

fn folder_value(uid: &str, perms: &IndexMap<Name, Value>, record: &FolderRecord) -> Value {
    let mut folder = IndexMap::new();
    folder.insert(Name::new("__typename"), Value::from("Folder"));
    folder.insert(Name::new("name"), Value::from(record.name.clone()));
    folder.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(uid, &record.revision_ts, &record.metadata_ts, &record.trashed_ts, &record.parent_folder_uid)),
    );
    folder.insert(
        Name::new("permissions"),
        Value::Object(perms.clone()),
    );
    folder.insert(Name::new("isWarpPack"), Value::from(record.is_warp_pack));
    Value::Object(folder)
}

fn notebook_value(uid: &str, perms: &IndexMap<Name, Value>, record: &NotebookRecord) -> Value {
    let mut notebook = IndexMap::new();
    notebook.insert(Name::new("__typename"), Value::from("Notebook"));
    notebook.insert(Name::new("data"), Value::from(record.data.clone()));
    notebook.insert(Name::new("title"), Value::from(record.title.clone()));
    notebook.insert(
        Name::new("aiDocumentId"),
        record
            .ai_document_id
            .as_ref()
            .map(|s| Value::from(s.clone()))
            .unwrap_or(Value::Null),
    );
    notebook.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(uid, &record.revision_ts, &record.metadata_ts, &record.trashed_ts, &record.parent_folder_uid)),
    );
    notebook.insert(
        Name::new("permissions"),
        Value::Object(perms.clone()),
    );
    Value::Object(notebook)
}

fn generic_string_object_value(uid: &str, perms: &IndexMap<Name, Value>, record: &GenericStringObjectRecord) -> Value {
    let mut gso = IndexMap::new();
    gso.insert(Name::new("__typename"), Value::from("GenericStringObject"));
    gso.insert(
        Name::new("format"),
        Value::Enum(Name::new(record.format.as_str())),
    );
    gso.insert(
        Name::new("serializedModel"),
        Value::from(record.serialized_model.clone()),
    );
    gso.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(uid, &record.revision_ts, &record.metadata_ts, &record.trashed_ts, &record.parent_folder_uid)),
    );
    gso.insert(
        Name::new("permissions"),
        Value::Object(perms.clone()),
    );
    Value::Object(gso)
}

fn cloud_object_output_for(inner: Value) -> Value {
    response_output(
        "CloudObjectOutput",
        IndexMap::from([(Name::new("object"), inner)]),
    )
}

pub fn cloud_object_by_uid(uid: &str) -> Option<Value> {
    let guard = DriveStore::global();
    let store = guard.as_ref()?;
    if let Some(record) = store.snapshot.workflows.get(uid) {
        return Some(cloud_object_output_for(workflow_value(uid, &permissions_for(&store.snapshot, uid), record)));
    }
    if let Some(record) = store.snapshot.notebooks.get(uid) {
        return Some(cloud_object_output_for(notebook_value(uid, &permissions_for(&store.snapshot, uid), record)));
    }
    if let Some(record) = store.snapshot.generic_string_objects.get(uid) {
        return Some(cloud_object_output_for(generic_string_object_value(uid, &permissions_for(&store.snapshot, uid), record)));
    }
    if let Some(record) = store.snapshot.folders.get(uid) {
        return Some(cloud_object_output_for(folder_value(uid, &permissions_for(&store.snapshot, uid), record)));
    }
    None
}

pub fn append_drive_objects(out: &mut IndexMap<Name, Value>) {
    let guard = DriveStore::global();
    let Some(store) = guard.as_ref() else {
        return;
    };

    if !store.snapshot.workflows.is_empty() {
        let workflows: Vec<Value> = store
            .snapshot
            .workflows
            .iter()
            .map(|(uid, record)| workflow_value(uid, &permissions_for(&store.snapshot, uid), record))
            .collect();
        out.insert(Name::new("workflows"), Value::List(workflows));
    }

    if !store.snapshot.folders.is_empty() {
        let folders: Vec<Value> = store
            .snapshot
            .folders
            .iter()
            .map(|(uid, record)| folder_value(uid, &permissions_for(&store.snapshot, uid), record))
            .collect();
        out.insert(Name::new("folders"), Value::List(folders));
    }

    if !store.snapshot.notebooks.is_empty() {
        let notebooks: Vec<Value> = store
            .snapshot
            .notebooks
            .iter()
            .map(|(uid, record)| notebook_value(uid, &permissions_for(&store.snapshot, uid), record))
            .collect();
        out.insert(Name::new("notebooks"), Value::List(notebooks));
    }

    let mut gso_list = out
        .remove(&Name::new("genericStringObjects"))
        .and_then(|v| match v {
            Value::List(list) => Some(list),
            _ => None,
        })
        .unwrap_or_default();
    for (uid, record) in &store.snapshot.generic_string_objects {
        gso_list.push(generic_string_object_value(uid, &permissions_for(&store.snapshot, uid), record));
    }
    if !gso_list.is_empty() {
        out.insert(Name::new("genericStringObjects"), Value::List(gso_list));
    }

    let deleted = &store.snapshot.deleted;
    let list = |v: &[String]| Value::List(v.iter().map(|u| Value::from(u.clone())).collect());
    let mut deleted_obj = IndexMap::new();
    deleted_obj.insert(Name::new("folderUids"), list(&deleted.folder_uids));
    deleted_obj.insert(Name::new("genericStringObjectUids"), list(&deleted.generic_string_object_uids));
    deleted_obj.insert(Name::new("notebookUids"), list(&deleted.notebook_uids));
    deleted_obj.insert(Name::new("workflowUids"), list(&deleted.workflow_uids));
    out.insert(Name::new("deletedObjectUids"), Value::Object(deleted_obj));
}

fn object_update_success(revision_ts: &str) -> Value {
    let mut success = IndexMap::new();
    success.insert(Name::new("__typename"), Value::from("ObjectUpdateSuccess"));
    success.insert(Name::new("lastEditorUid"), Value::from("owner"));
    success.insert(Name::new("revisionTs"), Value::from(revision_ts));
    Value::Object(success)
}

pub fn create_workflow(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let data = input_string(resolver, "input", "data").unwrap_or_default();
    let uid = Uuid::new_v4().to_string();
    let ts = DriveStore::now_ts();
    let record = WorkflowRecord {
        data,
        revision_ts: ts.clone(),
        metadata_ts: ts.clone(),
        trashed_ts: None,
        parent_folder_uid: None,
    };

    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store.snapshot.workflows.insert(uid.clone(), record.clone());
        store.persist()?;
    }

    Ok(response_output(
        "CreateWorkflowOutput",
        IndexMap::from([
            (Name::new("workflow"), workflow_value(&uid, &default_permissions(), &record)),
            (Name::new("revisionTs"), Value::from(record.revision_ts)),
        ]),
    ))
}

pub fn update_workflow(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid")
        .ok_or_else(|| async_graphql::Error::new("updateWorkflow missing uid"))?;
    let data = input_string(resolver, "input", "data").unwrap_or_default();
    let ts = DriveStore::now_ts();

    let record = {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let mut record = store
            .snapshot
            .workflows
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| WorkflowRecord {
                data: String::new(),
                revision_ts: ts.clone(),
                metadata_ts: ts.clone(),
                trashed_ts: None,
                parent_folder_uid: None,
            });
        record.data = data;
        record.revision_ts = ts.clone();
        record.metadata_ts = ts.clone();
        store.snapshot.workflows.insert(uid.clone(), record.clone());
        store.persist()?;
        record
    };

    Ok(response_output(
        "UpdateWorkflowOutput",
        IndexMap::from([(
            Name::new("update"),
            object_update_success(&record.revision_ts),
        )]),
    ))
}

pub fn create_folder(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let name = input_string(resolver, "input", "name").unwrap_or_else(|| "Folder".into());
    let uid = Uuid::new_v4().to_string();
    let ts = DriveStore::now_ts();
    let record = FolderRecord {
        name,
        revision_ts: ts.clone(),
        metadata_ts: ts.clone(),
        is_warp_pack: false,
        trashed_ts: None,
        parent_folder_uid: None,
    };

    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store.snapshot.folders.insert(uid.clone(), record.clone());
        store.persist()?;
    }

    Ok(response_output(
        "CreateFolderOutput",
        IndexMap::from([
            (Name::new("folder"), folder_value(&uid, &default_permissions(), &record)),
            (Name::new("revisionTs"), Value::from(record.revision_ts)),
        ]),
    ))
}

pub fn create_notebook(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let data = input_string(resolver, "input", "data").unwrap_or_default();
    let title = input_string(resolver, "input", "title").unwrap_or_else(|| "Notebook".into());
    let ai_document_id = input_string(resolver, "input", "aiDocumentId");
    let uid = Uuid::new_v4().to_string();
    let ts = DriveStore::now_ts();
    let record = NotebookRecord {
        data,
        title,
        ai_document_id,
        revision_ts: ts.clone(),
        metadata_ts: ts.clone(),
        trashed_ts: None,
        parent_folder_uid: None,
    };

    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store.snapshot.notebooks.insert(uid.clone(), record.clone());
        store.persist()?;
    }

    Ok(response_output(
        "CreateNotebookOutput",
        IndexMap::from([
            (Name::new("notebook"), notebook_value(&uid, &default_permissions(), &record)),
            (Name::new("revisionTs"), Value::from(record.revision_ts)),
        ]),
    ))
}

pub fn update_notebook(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid")
        .ok_or_else(|| async_graphql::Error::new("updateNotebook missing uid"))?;
    let ts = DriveStore::now_ts();

    let record = {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let mut record = store
            .snapshot
            .notebooks
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| NotebookRecord {
                data: String::new(),
                title: "Notebook".into(),
                ai_document_id: None,
                revision_ts: ts.clone(),
                metadata_ts: ts.clone(),
                trashed_ts: None,
                parent_folder_uid: None,
            });
        if let Some(data) = input_string(resolver, "input", "data") {
            record.data = data;
        }
        if let Some(title) = input_string(resolver, "input", "title") {
            record.title = title;
        }
        record.revision_ts = ts.clone();
        record.metadata_ts = ts.clone();
        store.snapshot.notebooks.insert(uid.clone(), record.clone());
        store.persist()?;
        record
    };

    Ok(response_output(
        "UpdateNotebookOutput",
        IndexMap::from([(
            Name::new("update"),
            object_update_success(&record.revision_ts),
        )]),
    ))
}

pub fn create_generic_string_object(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let serialized_model = input_nested_string(
        resolver,
        "input",
        "genericStringObject",
        "serializedModel",
    )
    .unwrap_or_default();
    let format = input_nested_enum_name(
        resolver,
        "input",
        "genericStringObject",
        "format",
    )
    .unwrap_or_else(|| "JsonEnvVarCollection".into());
    let client_id = input_nested_string(
        resolver,
        "input",
        "genericStringObject",
        "clientId",
    );
    Ok(create_generic_string_object_inner(serialized_model, format, client_id))
}

fn create_generic_string_object_inner(
    serialized_model: String,
    format: String,
    client_id: Option<String>,
) -> Value {
    let uid = Uuid::new_v4().to_string();
    let ts = DriveStore::now_ts();
    let record = GenericStringObjectRecord {
        format,
        serialized_model,
        revision_ts: ts.clone(),
        metadata_ts: ts.clone(),
        client_id: client_id.clone(),
        trashed_ts: None,
        parent_folder_uid: None,
    };

    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store
            .snapshot
            .generic_string_objects
            .insert(uid.clone(), record.clone());
        let _ = store.persist();
    }

    let client_id = client_id.unwrap_or_else(|| uid.clone());
    response_output(
        "CreateGenericStringObjectOutput",
        IndexMap::from([
            (
                Name::new("clientId"),
                Value::from(client_id),
            ),
            (
                Name::new("genericStringObject"),
                generic_string_object_value(&uid, &default_permissions(), &record),
            ),
            (Name::new("revisionTs"), Value::from(record.revision_ts)),
        ]),
    )
}

pub fn update_generic_string_object(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid")
        .ok_or_else(|| async_graphql::Error::new("updateGenericStringObject missing uid"))?;
    let serialized_model = input_string(resolver, "input", "serializedModel").unwrap_or_default();
    let ts = DriveStore::now_ts();

    let record = {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let mut record = store
            .snapshot
            .generic_string_objects
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| GenericStringObjectRecord {
                format: "JsonEnvVarCollection".into(),
                serialized_model: String::new(),
                revision_ts: ts.clone(),
                metadata_ts: ts.clone(),
                client_id: None,
                trashed_ts: None,
                parent_folder_uid: None,
            });
        record.serialized_model = serialized_model;
        record.revision_ts = ts.clone();
        record.metadata_ts = ts.clone();
        store
            .snapshot
            .generic_string_objects
            .insert(uid.clone(), record.clone());
        store.persist()?;
        record
    };

    Ok(response_output(
        "UpdateGenericStringObjectOutput",
        IndexMap::from([(
            Name::new("update"),
            object_update_success(&record.revision_ts),
        )]),
    ))
}

macro_rules! with_record_fields {
    ($store:expr, $uid:expr, $body:expr) => {
        match $store
            .snapshot
            .workflows
            .get_mut($uid)
            .map(|r| (&mut r.revision_ts, &mut r.metadata_ts, &mut r.trashed_ts, &mut r.parent_folder_uid))
            .or_else(|| $store.snapshot.folders.get_mut($uid).map(|r| {
                (&mut r.revision_ts, &mut r.metadata_ts, &mut r.trashed_ts, &mut r.parent_folder_uid)
            }))
            .or_else(|| $store.snapshot.notebooks.get_mut($uid).map(|r| {
                (&mut r.revision_ts, &mut r.metadata_ts, &mut r.trashed_ts, &mut r.parent_folder_uid)
            }))
            .or_else(|| {
                $store
                    .snapshot
                    .generic_string_objects
                    .get_mut($uid)
                    .map(|r| (&mut r.revision_ts, &mut r.metadata_ts, &mut r.trashed_ts, &mut r.parent_folder_uid))
            }) {
            Some((revision_ts, metadata_ts, trashed_ts, parent_folder_uid)) => {
                let body: &dyn Fn(&mut String, &mut String, &mut Option<String>, &mut Option<String>) =
                    &$body;
                body(revision_ts, metadata_ts, trashed_ts, parent_folder_uid);
                true
            }
            None => false,
        }
    };
}

fn metadata_output(uid: &str, ts: &str, trashed: bool) -> Value {
    let space = space_owner();
    let mut meta = object_metadata(uid, &space);
    meta.insert(Name::new("revisionTs"), Value::from(ts));
    meta.insert(Name::new("metadataLastUpdatedTs"), Value::from(ts));
    meta.insert(
        Name::new("trashedTs"),
        if trashed { Value::from(ts) } else { Value::Null },
    );
    Value::Object(meta)
}

fn set_trash(resolver: &ResolverContext<'_>, trash: bool) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let ts = DriveStore::now_ts();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let ts_now = ts.clone();
        // Unknown uids are a no-op success (embedded stack is lenient, like updateWorkflow).
        with_record_fields!(store, &uid, |rev, meta, trashed, _parent| {
            *trashed = if trash { Some(ts_now.clone()) } else { None };
            *rev = ts_now.clone();
            *meta = ts_now.clone();
        });
        store.persist()?;
    }
    let type_name = if trash { "TrashObjectOutput" } else { "UntrashObjectOutput" };
    Ok(response_output(
        type_name,
        IndexMap::from([
            (Name::new("metadata"), metadata_output(&uid, &ts, trash)),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn trash_object(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    set_trash(resolver, true)
}

pub fn untrash_object(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    set_trash(resolver, false)
}

pub fn move_object(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let new_folder = input_string(resolver, "input", "newFolderUid");
    let ts = DriveStore::now_ts();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let ts_now = ts.clone();
        with_record_fields!(store, &uid, |rev, meta, _trashed, parent| {
            *parent = new_folder.clone();
            *rev = ts_now.clone();
            *meta = ts_now.clone();
        });
        store.persist()?;
    }
    Ok(response_output(
        "MoveObjectOutput",
        IndexMap::from([
            (Name::new("metadata"), metadata_output(&uid, &ts, false)),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn update_folder(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid")
        .ok_or_else(|| async_graphql::Error::new("updateFolder missing uid"))?;
    let name = input_string(resolver, "input", "name").unwrap_or_else(|| "Folder".into());
    let ts = DriveStore::now_ts();
    let record = {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let mut record = store.snapshot.folders.get(&uid).cloned().unwrap_or_else(|| FolderRecord {
            name: String::new(),
            revision_ts: ts.clone(),
            metadata_ts: ts.clone(),
            is_warp_pack: false,
            trashed_ts: None,
            parent_folder_uid: None,
        });
        record.name = name;
        record.revision_ts = ts.clone();
        record.metadata_ts = ts.clone();
        store.snapshot.folders.insert(uid.clone(), record.clone());
        store.persist()?;
        record
    };
    Ok(response_output(
        "UpdateFolderOutput",
        IndexMap::from([(
            Name::new("update"),
            object_update_success(&record.revision_ts),
        )]),
    ))
}

fn input_enum(resolver: &ResolverContext<'_>, field: &str) -> Option<String> {
    let root = resolver.args.get("input")?;
    root.object().ok()?.get(field)?.enum_name().ok().map(|n| n.to_string())
}

fn input_string_list(resolver: &ResolverContext<'_>, field: &str) -> Vec<String> {
    let Some(root) = resolver.args.get("input") else { return vec![] };
    let Some(obj) = root.object().ok() else { return vec![] };
    let Some(list) = obj.get(field).and_then(|v| v.list().ok()) else { return vec![] };
    list.iter().filter_map(|v| v.string().ok().map(str::to_string)).collect()
}

fn remove_object(snapshot: &mut DriveSnapshot, uid: &str, deleted: &mut Vec<String>) {
    if snapshot.workflows.remove(uid).is_some() {
        snapshot.deleted.workflow_uids.push(uid.to_string());
        deleted.push(uid.to_string());
    } else if snapshot.notebooks.remove(uid).is_some() {
        snapshot.deleted.notebook_uids.push(uid.to_string());
        deleted.push(uid.to_string());
    } else if snapshot.generic_string_objects.remove(uid).is_some() {
        snapshot.deleted.generic_string_object_uids.push(uid.to_string());
        deleted.push(uid.to_string());
    } else if snapshot.folders.remove(uid).is_some() {
        snapshot.deleted.folder_uids.push(uid.to_string());
        deleted.push(uid.to_string());
    } else {
        return;
    }
    snapshot.object_guests.remove(uid);
    snapshot.link_permissions.remove(uid);
    snapshot.object_owners.remove(uid);
    // Cascade to folder children.
    let children: Vec<String> = snapshot
        .workflows
        .iter()
        .chain(std::iter::empty())
        .map(|(k, r)| (k.clone(), r.parent_folder_uid.clone()))
        .chain(snapshot.notebooks.iter().map(|(k, r)| (k.clone(), r.parent_folder_uid.clone())))
        .chain(snapshot.folders.iter().map(|(k, r)| (k.clone(), r.parent_folder_uid.clone())))
        .chain(snapshot.generic_string_objects.iter().map(|(k, r)| (k.clone(), r.parent_folder_uid.clone())))
        .filter(|(_, parent)| parent.as_deref() == Some(uid))
        .map(|(k, _)| k)
        .collect();
    for child in children {
        remove_object(snapshot, &child, deleted);
    }
}

pub fn delete_object(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let mut deleted = Vec::new();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        remove_object(&mut store.snapshot, &uid, &mut deleted);
        store.persist()?;
    }
    Ok(response_output(
        "DeleteObjectOutput",
        IndexMap::from([
            (Name::new("deletedUids"), Value::List(deleted.iter().map(|u| Value::from(u.clone())).collect())),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn empty_trash(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let _ = resolver;
    let mut deleted = Vec::new();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let trashed: Vec<String> = store.snapshot.workflows.iter().filter(|(_, r)| r.trashed_ts.is_some()).map(|(k, _)| k.clone())
            .chain(store.snapshot.folders.iter().filter(|(_, r)| r.trashed_ts.is_some()).map(|(k, _)| k.clone()))
            .chain(store.snapshot.notebooks.iter().filter(|(_, r)| r.trashed_ts.is_some()).map(|(k, _)| k.clone()))
            .chain(store.snapshot.generic_string_objects.iter().filter(|(_, r)| r.trashed_ts.is_some()).map(|(k, _)| k.clone()))
            .collect();
        for uid in &trashed {
            remove_object(&mut store.snapshot, uid, &mut deleted);
        }
        store.persist()?;
    }
    Ok(response_output(
        "EmptyTrashOutput",
        IndexMap::from([
            (Name::new("deletedUids"), Value::List(deleted.iter().map(|u| Value::from(u.clone())).collect())),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn bulk_create_objects(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let mut outputs = Vec::new();
    if let Some(root) = resolver.args.get("input") {
        if let Ok(obj) = root.object() {
            if let Some(gso) = obj.get("genericStringObjects").and_then(|v| v.object().ok()) {
                if let Some(objects) = gso.get("objects").and_then(|v| v.list().ok()) {
                    for item in objects.iter() {
                        let Ok(item_obj) = item.object() else { continue };
                        let get_str = |name: &str| item_obj.get(name).and_then(|v| v.string().ok().map(str::to_string));
                        let format = item_obj
                            .get("format")
                            .and_then(|v| v.enum_name().ok().map(|n| n.to_string()))
                            .unwrap_or_else(|| "JsonEnvVarCollection".into());
                        outputs.push(create_generic_string_object_inner(
                            get_str("serializedModel").unwrap_or_default(),
                            format,
                            get_str("clientId"),
                        ));
                    }
                }
            }
        }
    }
    let mut inner = IndexMap::new();
    inner.insert(Name::new("objects"), Value::List(outputs));
    Ok(response_output(
        "BulkCreateObjectsOutput",
        IndexMap::from([(
            Name::new("genericStringObjects"),
            Value::Object(inner),
        )]),
    ))
}

fn permissions_output(uid: &str) -> Value {
    let guard = DriveStore::global();
    match guard.as_ref() {
        Some(store) => Value::Object(permissions_for(&store.snapshot, uid)),
        None => Value::Object(default_permissions()),
    }
}

pub fn add_object_guests(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "objectUid").unwrap_or_default();
    let level = input_enum(resolver, "accessLevel").unwrap_or_else(|| "Viewer".into());
    let emails = input_string_list(resolver, "userEmails");
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        let guests = store.snapshot.object_guests.entry(uid.clone()).or_default();
        for email in emails {
            if !guests.iter().any(|g| g.email == email) {
                guests.push(GuestRecord { email, access_level: level.clone() });
            }
        }
        store.persist()?;
    }
    Ok(response_output(
        "AddObjectGuestsOutput",
        IndexMap::from([
            (Name::new("objectPermissions"), permissions_output(&uid)),
            (Name::new("userProfiles"), Value::List(vec![])),
        ]),
    ))
}

pub fn update_object_guests(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "objectUid").unwrap_or_default();
    let level = input_enum(resolver, "accessLevel");
    let emails = input_string_list(resolver, "emails");
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        if let Some(level) = level {
            if let Some(guests) = store.snapshot.object_guests.get_mut(&uid) {
                for g in guests.iter_mut() {
                    if emails.is_empty() || emails.contains(&g.email) {
                        g.access_level = level.clone();
                    }
                }
            }
        }
        store.persist()?;
    }
    Ok(response_output(
        "UpdateObjectGuestsOutput",
        IndexMap::from([(Name::new("objectPermissions"), permissions_output(&uid))]),
    ))
}

pub fn remove_object_guest(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "objectUid").unwrap_or_default();
    let email = input_string(resolver, "input", "email");
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        if let Some(guests) = store.snapshot.object_guests.get_mut(&uid) {
            guests.retain(|g| Some(&g.email) != email.as_ref());
        }
        store.persist()?;
    }
    Ok(response_output(
        "RemoveObjectGuestOutput",
        IndexMap::from([(Name::new("objectPermissions"), permissions_output(&uid))]),
    ))
}

pub fn set_object_link_permissions(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let level = input_enum(resolver, "accessLevel");
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        match level {
            Some(level) => {
                store.snapshot.link_permissions.insert(uid.clone(), level);
            }
            None => {
                store.snapshot.link_permissions.remove(&uid);
            }
        }
        store.persist()?;
    }
    Ok(response_output(
        "SetObjectLinkPermissionsOutput",
        IndexMap::from([(Name::new("success"), Value::from(true))]),
    ))
}

pub fn remove_object_link_permissions(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store.snapshot.link_permissions.remove(&uid);
        store.persist()?;
    }
    Ok(response_output(
        "RemoveObjectLinkPermissionsOutput",
        IndexMap::from([(Name::new("success"), Value::from(true))]),
    ))
}

pub fn leave_object(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "objectUid").unwrap_or_default();
    Ok(response_output(
        "LeaveObjectOutput",
        IndexMap::from([(Name::new("objectUid"), Value::from(uid))]),
    ))
}

fn transfer_owner(
    resolver: &ResolverContext<'_>,
    typename: &str,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    let owner = (|| {
        let root = resolver.args.get("input")?;
        let obj = root.object().ok()?;
        let owner_obj = obj.get("owner")?.object().ok()?;
        let ty = owner_obj.get("type").and_then(|v| v.enum_name().ok().map(|n| n.to_string())).unwrap_or_else(|| "User".into());
        let owner_uid = owner_obj.get("uid").and_then(|v| v.string().ok().map(str::to_string)).unwrap_or_else(|| "owner".into());
        Some(serde_json::json!({"__typename": ty.clone(), "type": ty, "uid": owner_uid}))
    })();
    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        if let Some(owner) = owner {
            store.snapshot.object_owners.insert(uid.clone(), owner);
        }
        store.persist()?;
    }
    Ok(response_output(
        typename,
        IndexMap::from([
            (Name::new("metadata"), metadata_output(&uid, &DriveStore::now_ts(), false)),
            (Name::new("success"), Value::from(true)),
        ]),
    ))
}

pub fn transfer_workflow_owner(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    transfer_owner(resolver, "TransferWorkflowOwnerOutput")
}
pub fn transfer_notebook_owner(resolver: &ResolverContext<'_>) -> Result<Value, async_graphql::Error> {
    transfer_owner(resolver, "TransferNotebookOwnerOutput")
}
pub fn transfer_generic_string_object_owner(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    transfer_owner(resolver, "TransferGenericStringObjectOwnerOutput")
}

pub fn update_notebook_edit_access(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    Ok(response_output(
        "UpdateNotebookEditAccessOutput",
        IndexMap::from([
            (Name::new("accepted"), Value::from(true)),
            (Name::new("metadata"), metadata_output(&uid, &DriveStore::now_ts(), false)),
        ]),
    ))
}

fn mcp_client_config_output(serialized: &str) -> Value {
    let model: serde_json::Value = serde_json::from_str(serialized).unwrap_or(serde_json::json!({}));
    let url = model.get("url").and_then(|v| v.as_str());
    let transport = if url.is_some() { "URL" } else { "COMMAND" };
    let (header_name, header_value) = model
        .get("headers")
        .and_then(|h| h.as_object())
        .and_then(|o| o.iter().next().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())))
        .map(|(k, v)| (Some(Value::from(k)), Some(Value::from(v))))
        .unwrap_or((None, None));
    response_output(
        "CreateManagedMcpClientConfigOutput",
        IndexMap::from([
            (Name::new("transportKind"), Value::Enum(Name::new(transport))),
            (Name::new("mcpConfigJson"), Value::from(serialized.to_string())),
            (Name::new("proxyUrl"), url.map(Value::from).unwrap_or(Value::Null)),
            (Name::new("proxyToken"), Value::Null),
            (Name::new("authorizationHeaderName"), header_name.unwrap_or(Value::Null)),
            (Name::new("authorizationHeaderValue"), header_value.unwrap_or(Value::Null)),
            (Name::new("expiresAt"), Value::Null),
        ]),
    )
}

fn mcp_config_for_uid(uid: &str) -> Value {
    let guard = DriveStore::global();
    let serialized = guard
        .as_ref()
        .and_then(|s| s.snapshot.generic_string_objects.get(uid))
        .map(|r| r.serialized_model.clone());
    match serialized {
        Some(serialized) => mcp_client_config_output(&serialized),
        None => mcp_client_config_output("{}"),
    }
}

pub fn create_managed_mcp_client_config(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uid = input_string(resolver, "input", "uid").unwrap_or_default();
    Ok(mcp_config_for_uid(&uid))
}

pub fn create_managed_mcp_client_configs(
    resolver: &ResolverContext<'_>,
) -> Result<Value, async_graphql::Error> {
    let uids = input_string_list(resolver, "uids");
    let results: Vec<Value> = uids
        .iter()
        .map(|uid| {
            Value::Object(IndexMap::from([
                (Name::new("uid"), Value::from(uid.clone())),
                (Name::new("result"), mcp_config_for_uid(uid)),
            ]))
        })
        .collect();
    Ok(response_output(
        "CreateManagedMcpClientConfigsOutput",
        IndexMap::from([(Name::new("results"), Value::List(results))]),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_roundtrip_value_has_typename() {
        let record = WorkflowRecord {
            data: "{\"name\":\"test\"}".into(),
            revision_ts: EPOCH.into(),
            metadata_ts: EPOCH.into(),
            trashed_ts: None,
            parent_folder_uid: None,
        };
        let v = workflow_value("wf-1", &default_permissions(), &record);
        let Value::Object(obj) = v else {
            panic!("expected object");
        };
        assert!(matches!(
            obj.get(&Name::new("__typename")),
            Some(Value::String(s)) if s == "Workflow"
        ));
    }

    #[test]
    fn seed_welcome_objects_only_when_empty() {
        let mut snapshot = DriveSnapshot::default();
        seed_welcome_objects(&mut snapshot);
        assert!(snapshot.folders.contains_key(WELCOME_FOLDER_UID));
        let workflow = snapshot
            .workflows
            .get(WELCOME_WORKFLOW_UID)
            .expect("seeded workflow");
        assert_eq!(
            workflow.parent_folder_uid.as_deref(),
            Some(WELCOME_FOLDER_UID)
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&workflow.data).expect("workflow data is JSON");
        assert_eq!(parsed["name"], "list-files");
        assert_eq!(parsed["command"], "ls -la");
        // Second-style load with existing objects must not duplicate/reset.
        seed_welcome_objects(&mut snapshot);
        assert_eq!(snapshot.workflows.len(), 1);
    }

    #[test]
    fn env_var_collection_format_roundtrip() {
        let record = GenericStringObjectRecord {
            format: "JsonEnvVarCollection".into(),
            serialized_model: "{}".into(),
            revision_ts: EPOCH.into(),
            metadata_ts: EPOCH.into(),
            client_id: None,
            trashed_ts: None,
            parent_folder_uid: None,
        };
        let v = generic_string_object_value("env-1", &default_permissions(), &record);
        let Value::Object(obj) = v else {
            panic!("expected object");
        };
        assert!(matches!(
            obj.get(&Name::new("format")),
            Some(Value::Enum(n)) if n == "JsonEnvVarCollection"
        ));
    }
}