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
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct FolderRecord {
    name: String,
    revision_ts: String,
    metadata_ts: String,
    is_warp_pack: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct NotebookRecord {
    data: String,
    title: String,
    ai_document_id: Option<String>,
    revision_ts: String,
    metadata_ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct GenericStringObjectRecord {
    format: String,
    serialized_model: String,
    revision_ts: String,
    metadata_ts: String,
    /// Client id from create input (echoed in create response).
    client_id: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DriveSnapshot {
    workflows: HashMap<String, WorkflowRecord>,
    folders: HashMap<String, FolderRecord>,
    notebooks: HashMap<String, NotebookRecord>,
    generic_string_objects: HashMap<String, GenericStringObjectRecord>,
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
        let snapshot = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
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

fn drive_store_path() -> PathBuf {
    let base = std::env::var("WARP_DATA_DIR").unwrap_or_else(|_| ".warp-data".into());
    PathBuf::from(base).join("drive_objects.json")
}

fn object_metadata_full(uid: &str, revision_ts: &str, metadata_ts: &str) -> IndexMap<Name, Value> {
    let space = space_owner();
    let mut meta = object_metadata(uid, &space);
    meta.insert(Name::new("revisionTs"), Value::from(revision_ts));
    meta.insert(Name::new("metadataLastUpdatedTs"), Value::from(metadata_ts));
    meta.insert(Name::new("currentEditorUid"), Value::from("owner"));
    meta.insert(Name::new("lastEditorUid"), Value::from("owner"));
    meta.insert(Name::new("trashedTs"), Value::Null);
    meta
}

fn workflow_value(uid: &str, record: &WorkflowRecord) -> Value {
    let space = space_owner();
    let mut workflow = IndexMap::new();
    workflow.insert(Name::new("__typename"), Value::from("Workflow"));
    workflow.insert(Name::new("data"), Value::from(record.data.clone()));
    workflow.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(
            uid,
            &record.revision_ts,
            &record.metadata_ts,
        )),
    );
    workflow.insert(
        Name::new("permissions"),
        Value::Object(object_permissions(&space)),
    );
    Value::Object(workflow)
}

fn folder_value(uid: &str, record: &FolderRecord) -> Value {
    let space = space_owner();
    let mut folder = IndexMap::new();
    folder.insert(Name::new("__typename"), Value::from("Folder"));
    folder.insert(Name::new("name"), Value::from(record.name.clone()));
    folder.insert(
        Name::new("metadata"),
        Value::Object(object_metadata_full(
            uid,
            &record.revision_ts,
            &record.metadata_ts,
        )),
    );
    folder.insert(
        Name::new("permissions"),
        Value::Object(object_permissions(&space)),
    );
    folder.insert(Name::new("isWarpPack"), Value::from(record.is_warp_pack));
    Value::Object(folder)
}

fn notebook_value(uid: &str, record: &NotebookRecord) -> Value {
    let space = space_owner();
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
        Value::Object(object_metadata_full(
            uid,
            &record.revision_ts,
            &record.metadata_ts,
        )),
    );
    notebook.insert(
        Name::new("permissions"),
        Value::Object(object_permissions(&space)),
    );
    Value::Object(notebook)
}

fn generic_string_object_value(uid: &str, record: &GenericStringObjectRecord) -> Value {
    let space = space_owner();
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
        Value::Object(object_metadata_full(
            uid,
            &record.revision_ts,
            &record.metadata_ts,
        )),
    );
    gso.insert(
        Name::new("permissions"),
        Value::Object(object_permissions(&space)),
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
        return Some(cloud_object_output_for(workflow_value(uid, record)));
    }
    if let Some(record) = store.snapshot.notebooks.get(uid) {
        return Some(cloud_object_output_for(notebook_value(uid, record)));
    }
    if let Some(record) = store.snapshot.generic_string_objects.get(uid) {
        return Some(cloud_object_output_for(generic_string_object_value(uid, record)));
    }
    if let Some(record) = store.snapshot.folders.get(uid) {
        return Some(cloud_object_output_for(folder_value(uid, record)));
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
            .map(|(uid, record)| workflow_value(uid, record))
            .collect();
        out.insert(Name::new("workflows"), Value::List(workflows));
    }

    if !store.snapshot.folders.is_empty() {
        let folders: Vec<Value> = store
            .snapshot
            .folders
            .iter()
            .map(|(uid, record)| folder_value(uid, record))
            .collect();
        out.insert(Name::new("folders"), Value::List(folders));
    }

    if !store.snapshot.notebooks.is_empty() {
        let notebooks: Vec<Value> = store
            .snapshot
            .notebooks
            .iter()
            .map(|(uid, record)| notebook_value(uid, record))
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
        gso_list.push(generic_string_object_value(uid, record));
    }
    if !gso_list.is_empty() {
        out.insert(Name::new("genericStringObjects"), Value::List(gso_list));
    }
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
            (Name::new("workflow"), workflow_value(&uid, &record)),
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
            (Name::new("folder"), folder_value(&uid, &record)),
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
            (Name::new("notebook"), notebook_value(&uid, &record)),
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
    let uid = Uuid::new_v4().to_string();
    let ts = DriveStore::now_ts();
    let record = GenericStringObjectRecord {
        format,
        serialized_model,
        revision_ts: ts.clone(),
        metadata_ts: ts.clone(),
        client_id: client_id.clone(),
    };

    {
        let mut guard = DriveStore::global();
        let store = guard.as_mut().expect("drive store initialized");
        store
            .snapshot
            .generic_string_objects
            .insert(uid.clone(), record.clone());
        store.persist()?;
    }

    let client_id = client_id.unwrap_or_else(|| uid.clone());
    Ok(response_output(
        "CreateGenericStringObjectOutput",
        IndexMap::from([
            (
                Name::new("clientId"),
                Value::from(client_id),
            ),
            (
                Name::new("genericStringObject"),
                generic_string_object_value(&uid, &record),
            ),
            (Name::new("revisionTs"), Value::from(record.revision_ts)),
        ]),
    ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_roundtrip_value_has_typename() {
        let record = WorkflowRecord {
            data: "{\"name\":\"test\"}".into(),
            revision_ts: EPOCH.into(),
            metadata_ts: EPOCH.into(),
        };
        let v = workflow_value("wf-1", &record);
        let Value::Object(obj) = v else {
            panic!("expected object");
        };
        assert!(matches!(
            obj.get(&Name::new("__typename")),
            Some(Value::String(s)) if s == "Workflow"
        ));
    }

    #[test]
    fn env_var_collection_format_roundtrip() {
        let record = GenericStringObjectRecord {
            format: "JsonEnvVarCollection".into(),
            serialized_model: "{}".into(),
            revision_ts: EPOCH.into(),
            metadata_ts: EPOCH.into(),
            client_id: None,
        };
        let v = generic_string_object_value("env-1", &record);
        let Value::Object(obj) = v else {
            panic!("expected object");
        };
        assert!(matches!(
            obj.get(&Name::new("format")),
            Some(Value::Enum(n)) if n == "JsonEnvVarCollection"
        ));
    }
}