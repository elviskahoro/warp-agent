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
}