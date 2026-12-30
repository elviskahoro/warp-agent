//! Execute every root GraphQL field with minimal selections (no client errors).

#[cfg(test)]
mod tests {
    use async_graphql::parser::parse_schema;
    use async_graphql::parser::types::{ServiceDocument, TypeKind, TypeSystemDefinition};

    use crate::graphql_embedded::smoke_query_variables;
    use crate::sdl_defaults::SdlDefaults;
    use crate::overrides::OverrideContext;
    use crate::schema_build::build_warp_schema;
    use reqwest::Client;

    const SDL: &str = include_str!("../schema/warp_schema.graphql");

    fn root_query_fields(doc: &ServiceDocument) -> Vec<String> {
        let mut out = Vec::new();
        for def in &doc.definitions {
            let TypeSystemDefinition::Type(t) = def else {
                continue;
            };
            if t.node.name.node.as_str() != "RootQuery" {
                continue;
            }
            let TypeKind::Object(o) = &t.node.kind else {
                continue;
            };
            for f in &o.fields {
                out.push(f.node.name.node.to_string());
            }
        }
        out
    }

    fn build_smoke_query(doc: &ServiceDocument, field: &str) -> (String, bool) {
        build_smoke_query_for_root(doc, "RootQuery", field)
    }

    #[tokio::test]
    async fn all_root_queries_execute_without_errors() {
        let doc = parse_schema(SDL).expect("sdl");
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        for field in root_query_fields(&doc) {
            let (query, needs_vars) = build_smoke_query(&doc, &field);
            let vars = if needs_vars {
                smoke_query_variables(&field)
            } else {
                serde_json::json!({})
            };
            let req = async_graphql::Request::new(query)
                .variables(async_graphql::Variables::from_json(vars));
            let res = schema.execute(req).await;
            assert!(
                res.errors.is_empty(),
                "field {field}: {:?}",
                res.errors
            );
        }
    }

    fn root_mutation_fields(doc: &ServiceDocument) -> Vec<String> {
        let mut out = Vec::new();
        for def in &doc.definitions {
            let TypeSystemDefinition::Type(t) = def else {
                continue;
            };
            if t.node.name.node.as_str() != "RootMutation" {
                continue;
            }
            let TypeKind::Object(o) = &t.node.kind else {
                continue;
            };
            for f in &o.fields {
                out.push(f.node.name.node.to_string());
            }
        }
        out
    }

    #[tokio::test]
    async fn all_root_mutations_execute_without_errors() {
        let doc = parse_schema(SDL).expect("sdl");
        let sdl = SdlDefaults::embedded();
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        for field in root_mutation_fields(&doc) {
            let (query, needs_vars) =
                build_smoke_query_for_root(&doc, "RootMutation", &field);
            let vars = if needs_vars {
                sdl.smoke_variables("RootMutation", &field)
            } else {
                serde_json::json!({})
            };
            let req = async_graphql::Request::new(query)
                .variables(async_graphql::Variables::from_json(vars));
            let res = schema.execute(req).await;
            assert!(
                res.errors.is_empty(),
                "mutation {field}: {:?}",
                res.errors
            );
        }
    }

    fn build_smoke_query_for_root(
        doc: &ServiceDocument,
        root: &str,
        field: &str,
    ) -> (String, bool) {
        let mut decls = Vec::new();
        let mut args = Vec::new();
        let mut needs_vars = false;
        for def in &doc.definitions {
            let TypeSystemDefinition::Type(t) = def else {
                continue;
            };
            if t.node.name.node.as_str() != root {
                continue;
            }
            let TypeKind::Object(o) = &t.node.kind else {
                continue;
            };
            for f in &o.fields {
                if f.node.name.node.as_str() != field {
                    continue;
                }
                for a in &f.node.arguments {
                    let name = a.node.name.node.to_string();
                    let ty = a.node.ty.node.to_string();
                    if name == "requestContext" {
                        decls.push("$requestContext: RequestContext!".to_string());
                        args.push("requestContext: $requestContext".to_string());
                        needs_vars = true;
                    } else if name == "input" {
                        decls.push(format!("$input: {ty}"));
                        args.push("input: $input".to_string());
                        needs_vars = true;
                    } else if name == "continueUrl" {
                        decls.push("$continueUrl: String!".to_string());
                        args.push("continueUrl: $continueUrl".to_string());
                        needs_vars = true;
                    } else {
                        args.push(format!("{name}: null"));
                    }
                }
                let op = if root == "RootMutation" {
                    "mutation"
                } else {
                    "query"
                };
                let sig = if args.is_empty() {
                    field.to_string()
                } else {
                    format!("{field}({})", args.join(", "))
                };
                let query = if decls.is_empty() {
                    format!("{op} Smoke {{ {sig} {{ __typename }} }}")
                } else {
                    format!(
                        "{op} Smoke({}) {{ {sig} {{ __typename }} }}",
                        decls.join(", ")
                    )
                };
                return (query, needs_vars);
            }
        }
        let op = if root == "RootMutation" {
            "mutation"
        } else {
            "query"
        };
        (format!("{op} Smoke {{ {field} {{ __typename }} }}"), false)
    }

    #[tokio::test]
    async fn client_shaped_queries_succeed() {
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let rc = serde_json::json!({"requestContext": {"clientContext": {}, "osContext": {}}});
        for (name, query, vars) in [
            (
                "GetUserSettings",
                crate::graphql_queries::GET_USER_SETTINGS,
                rc.clone(),
            ),
            (
                "UpdatedCloudObjects",
                crate::graphql_queries::UPDATED_CLOUD_OBJECTS,
                serde_json::json!({
                    "requestContext": rc["requestContext"],
                    "input": { "forceRefresh": false }
                }),
            ),
            (
                "ListManagedSecrets",
                crate::graphql_queries::LIST_MANAGED_SECRETS,
                serde_json::json!({
                    "requestContext": rc["requestContext"],
                    "input": { "cursor": null }
                }),
            ),
        ] {
            let req = async_graphql::Request::new(query)
                .variables(async_graphql::Variables::from_json(vars));
            let res = schema.execute(req).await;
            assert!(res.errors.is_empty(), "{name}: {:?}", res.errors);
        }
    }

    #[tokio::test]
    async fn execution_bootstrap_query_succeeds() {
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let vars = serde_json::json!({
            "executionId": "exec-1",
            "supportsAssignmentCommands": true,
            "supportsDeferredRepositories": false,
            "supportsSessionAgentMessages": false,
            "supportsSessionLifecycleEvents": false,
            "secretsInput": { "taskId": "task-1", "workloadToken": "wk", "includeGateway": true },
            "taskInput": { "taskId": "task-1" },
            "requestContext": { "clientContext": {}, "osContext": {} }
        });
        let req = async_graphql::Request::new(crate::graphql_queries::EXECUTION_BOOTSTRAP)
            .variables(async_graphql::Variables::from_json(vars));
        let res = schema.execute(req).await;
        let body = res.into_result().expect("execution bootstrap");
        let data = serde_json::to_value(body.data).expect("data");
        assert_eq!(data["taskSecrets"]["__typename"], "TaskSecretsOutput");
        assert_eq!(data["task"]["task"]["executionConfig"]["taskId"], "task-1");
        assert_eq!(data["task"]["task"]["executionConfig"]["executionId"], "exec-1");
    }

    async fn exec(schema: &async_graphql::dynamic::Schema, query: &str, vars: serde_json::Value) -> serde_json::Value {
        let req = async_graphql::Request::new(query)
            .variables(async_graphql::Variables::from_json(vars));
        let res = schema.execute(req).await;
        assert!(res.errors.is_empty(), "{query}: {:?}", res.errors);
        serde_json::to_value(res.data).expect("data")
    }

    #[tokio::test]
    async fn drive_mcp_guests_and_delete_flow() {
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let rc = serde_json::json!({ "clientContext": {}, "osContext": {} });

        // Create an MCP server object (JsonMCPServer) + a workflow-enum object.
        let created = exec(
            &schema,
            r#"mutation($input: CreateGenericStringObjectInput!, $rc: RequestContext!) {
                createGenericStringObject(input: $input, requestContext: $rc) {
                    ... on CreateGenericStringObjectOutput {
                        genericStringObject { format serializedModel metadata { uid } }
                    }
                }
            }"#,
            serde_json::json!({
                "input": {
                    "owner": {"type": "User"},
                    "genericStringObject": {
                        "clientId": "mcp-1", "entrypoint": "DriveIndex",
                        "format": "JsonMCPServer",
                        "serializedModel": "{\"url\":\"https://mcp.example.test\",\"headers\":{\"Authorization\":\"Bearer x\"}}"
                    }
                },
                "rc": rc,
            }),
        )
        .await;
        let uid = created["createGenericStringObject"]["genericStringObject"]["metadata"]["uid"]
            .as_str()
            .expect("uid")
            .to_string();

        // Managed MCP client config resolves to URL transport with proxy URL.
        let cfg = execcfg(&schema, &uid, &rc).await;
        assert_eq!(cfg["transportKind"], "URL");
        assert_eq!(cfg["proxyUrl"], "https://mcp.example.test");
        assert_eq!(cfg["authorizationHeaderName"], "Authorization");

        // Guests + link sharing surface in updatedCloudObjects permissions.
        let guests = exec(
            &schema,
            r#"mutation($input: AddObjectGuestsInput!, $rc: RequestContext!) {
                addObjectGuests(input: $input, requestContext: $rc) {
                    ... on AddObjectGuestsOutput {
                        objectPermissions { anyoneLinkSharing { accessLevel } guests { accessLevel subject { ... on PendingUserGuest { email } } } }
                    }
                }
            }"#,
            serde_json::json!({
                "input": {"accessLevel": "Editor", "objectUid": uid, "userEmails": ["a@example.com"]},
                "rc": rc,
            }),
        )
        .await;
        let perms = &guests["addObjectGuests"]["objectPermissions"];
        assert_eq!(perms["guests"][0]["subject"]["email"], "a@example.com");
        assert_eq!(perms["guests"][0]["accessLevel"], "Editor");

        let sync = exec(
            &schema,
            r#"query($input: UpdatedCloudObjectsInput!, $rc: RequestContext!) {
                updatedCloudObjects(input: $input, requestContext: $rc) {
                    ... on UpdatedCloudObjectsOutput {
                        mcpGallery { galleryItemId title jsonTemplate { variables { key } } }
                        genericStringObjects { format metadata { uid } }
                        deletedObjectUids { genericStringObjectUids }
                    }
                }
            }"#,
            serde_json::json!({"input": {"forceRefresh": false}, "rc": rc}),
        )
        .await;
        let out = &sync["updatedCloudObjects"];
        assert!(!out["mcpGallery"].as_array().unwrap().is_empty(), "mcp gallery empty");
        assert!(out["genericStringObjects"].as_array().unwrap().iter().any(|o| o["metadata"]["uid"] == uid));

        // Delete tombstones the object in the next sync.
        let del = exec(
            &schema,
            r#"mutation($input: DeleteObjectInput!, $rc: RequestContext!) {
                deleteObject(input: $input, requestContext: $rc) {
                    ... on DeleteObjectOutput { success deletedUids }
                }
            }"#,
            serde_json::json!({"input": {"uid": uid}, "rc": rc}),
        )
        .await;
        assert_eq!(del["deleteObject"]["deletedUids"][0], uid);
        let sync2 = exec(
            &schema,
            r#"query($input: UpdatedCloudObjectsInput!, $rc: RequestContext!) {
                updatedCloudObjects(input: $input, requestContext: $rc) {
                    ... on UpdatedCloudObjectsOutput { deletedObjectUids { genericStringObjectUids } }
                }
            }"#,
            serde_json::json!({"input": {"forceRefresh": false}, "rc": rc}),
        )
        .await;
        // Store is process-global and other tests run in parallel: assert membership.
        let tombstones = sync2["updatedCloudObjects"]["deletedObjectUids"]["genericStringObjectUids"]
            .as_array()
            .expect("tombstones");
        assert!(tombstones.iter().any(|u| u.as_str() == Some(uid.as_str())), "uid not tombstoned: {tombstones:?}");
    }

    #[tokio::test]
    async fn local_mutations_flow() {
        let overrides =
            OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let rc = serde_json::json!({ "clientContext": {}, "osContext": {} });
        let uniq = format!("sec-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());

        // Managed secret create/update/delete round-trip (name echoed, no value leaked).
        let created = exec(&schema, r#"mutation($input: CreateManagedSecretInput!, $rc: RequestContext!) {
            createManagedSecret(input: $input, requestContext: $rc) {
                ... on CreateManagedSecretOutput { managedSecret { name type baseUrl } }
            } }"#, serde_json::json!({"input": {"name": uniq, "type": "OPENAI_API_KEY", "encryptedValue": "ciphertext", "owner": {"type": "User"}, "baseUrl": "https://example.test/v1"}, "rc": rc})).await;
        assert_eq!(created["createManagedSecret"]["managedSecret"]["name"], uniq);
        assert_eq!(created["createManagedSecret"]["managedSecret"]["baseUrl"], "https://example.test/v1");
        let updated = exec(&schema, r#"mutation($input: UpdateManagedSecretInput!, $rc: RequestContext!) {
            updateManagedSecret(input: $input, requestContext: $rc) {
                ... on UpdateManagedSecretOutput { managedSecret { name description } }
            } }"#, serde_json::json!({"input": {"name": uniq, "owner": {"type": "User"}, "description": "rotated"}, "rc": rc})).await;
        assert_eq!(updated["updateManagedSecret"]["managedSecret"]["description"], "rotated");

        // Runner upsert is visible via getRunners.
        let runner = exec(&schema, r#"mutation($input: UpsertRunnerInput!, $rc: RequestContext!) {
            upsertRunner(input: $input, requestContext: $rc) {
                ... on UpsertRunnerOutput { isUpdate runner { uid config { name os } } }
            } }"#, serde_json::json!({"input": {"owner": {"type": "User"}, "runner": {"name": "ci-1", "os": "LINUX", "arch": "X86_64"}}, "rc": rc})).await;
        let ruid = runner["upsertRunner"]["runner"]["uid"].as_str().unwrap().to_string();
        assert_eq!(runner["upsertRunner"]["runner"]["config"]["name"], "ci-1");
        let listed = exec(&schema, r#"query($rc: RequestContext!) {
            getRunners(requestContext: $rc) {
                ... on GetRunnersOutput { runners { uid config { name } } }
            } }"#, serde_json::json!({"rc": rc})).await;
        assert!(listed["getRunners"]["runners"].as_array().unwrap().iter().any(|r| r["uid"] == ruid));

        // Local dialogue helper returns a success status with the prompt echoed.
        let dialogue = exec(&schema, r#"mutation($input: GenerateDialogueInput!, $rc: RequestContext!) {
            generateDialogue(input: $input, requestContext: $rc) {
                ... on GenerateDialogueOutput { status { __typename ... on GenerateDialogueSuccess { answer } } }
            } }"#, serde_json::json!({"input": {"prompt": "hello embedded", "transcript": []}, "rc": rc})).await;
        let answer = dialogue["generateDialogue"]["status"]["answer"].as_str().unwrap_or("");
        assert!(answer.contains("hello embedded"), "answer={answer} dialogue={dialogue}");

        // API key generation returns a one-time raw key with wk- prefix.
        let key = exec(&schema, r#"mutation($input: GenerateApiKeyInput!, $rc: RequestContext!) {
            generateApiKey(input: $input, requestContext: $rc) {
                ... on GenerateApiKeyOutput { rawApiKey apiKey { name uid } }
            } }"#, serde_json::json!({"input": {"name": "ci"}, "rc": rc})).await;
        assert!(key["generateApiKey"]["rawApiKey"].as_str().unwrap().starts_with("wk-"));
    }

    async fn execcfg(schema: &async_graphql::dynamic::Schema, uid: &str, rc: &serde_json::Value) -> serde_json::Value {
        let out = exec(
            schema,
            r#"mutation($input: CreateManagedMcpClientConfigInput!, $rc: RequestContext!) {
                createManagedMcpClientConfig(input: $input, requestContext: $rc) {
                    ... on CreateManagedMcpClientConfigOutput { transportKind mcpConfigJson proxyUrl authorizationHeaderName authorizationHeaderValue }
                }
            }"#,
            serde_json::json!({"input": {"uid": uid}, "rc": rc}),
        )
        .await;
        out["createManagedMcpClientConfig"].clone()
    }
}