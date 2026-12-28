//! Build an async-graphql dynamic schema from `warp_schema.graphql` (Python `gen_schema.py`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_graphql::dynamic::{
    Field, FieldFuture, FieldValue, InputObject, InputValue, Interface, InterfaceField, Object,
    Scalar, Schema, SchemaError, Subscription, SubscriptionField, SubscriptionFieldFuture, Type,
    TypeRef, Union,
};
use async_graphql::parser::parse_schema;
use async_graphql::parser::types::{
    BaseType, FieldDefinition, InputValueDefinition, ServiceDocument, TypeDefinition, TypeKind,
    TypeSystemDefinition,
};
use async_graphql::parser::types::Type as ParsedType;
use async_graphql::{Name, Value};
use indexmap::IndexMap;

use crate::overrides::{OverrideContext, resolve_override};

const BUILTIN_SCALARS: &[&str] = &["String", "Int", "Float", "Boolean", "ID"];
const SDL: &str = include_str!("../schema/warp_schema.graphql");

pub struct DefaultContext {
    pub enum_first: HashMap<String, String>,
    pub union_first: HashMap<String, String>,
    pub interface_impl: HashMap<String, String>,
}

pub fn build_warp_schema(overrides: Arc<OverrideContext>) -> Result<Schema, SchemaError> {
    build_schema(SDL, overrides)
}

pub fn build_schema(sdl: &str, overrides: Arc<OverrideContext>) -> Result<Schema, SchemaError> {
    let doc = parse_schema(sdl).expect("warp_schema.graphql must parse");
    let ctx = Arc::new(collect_metadata(&doc));
    let (query, mutation, subscription) = root_names(&doc);

    let mut builder = Schema::build(
        query.as_str(),
        mutation.as_deref(),
        subscription.as_deref(),
    );

    for scalar in custom_scalars(&doc) {
        builder = builder.register(Type::Scalar(Scalar::new(scalar)));
    }
    for en in enums(&doc) {
        builder = builder.register(Type::Enum(en));
    }
    for input in input_objects(&doc) {
        builder = builder.register(Type::InputObject(input));
    }
    for iface in interfaces(&doc) {
        builder = builder.register(Type::Interface(iface));
    }
    for u in unions(&doc) {
        builder = builder.register(Type::Union(u));
    }

    for td in type_defs(&doc) {
        let TypeKind::Object(obj) = &td.kind else {
            continue;
        };
        let type_name = td.name.node.to_string();
        if subscription.as_deref() == Some(type_name.as_str()) {
            let mut sub = Subscription::new(type_name.clone());
            for f in &obj.fields {
                let ty = parser_type_to_ref(&f.node.ty.node);
                sub = sub.field(make_subscription_field(
                    &type_name,
                    &f.node,
                    ty,
                    overrides.clone(),
                ));
            }
            builder = builder.register(Type::Subscription(sub));
        } else {
            let mut o = Object::new(type_name.clone());
            for impl_name in &obj.implements {
                o = o.implement(impl_name.node.to_string());
            }
            for f in &obj.fields {
                let ty = parser_type_to_ref(&f.node.ty.node);
                o = o.field(make_field(
                    &type_name,
                    &f.node,
                    ty,
                    ctx.clone(),
                    overrides.clone(),
                ));
            }
            builder = builder.register(Type::Object(o));
        }
    }

    builder.finish()
}

fn collect_metadata(doc: &ServiceDocument) -> DefaultContext {
    let mut enum_first = HashMap::new();
    let mut union_first = HashMap::new();
    let mut interface_impl: HashMap<String, String> = HashMap::new();
    let mut object_implements: Vec<(String, Vec<String>)> = Vec::new();

    for def in &doc.definitions {
        let TypeSystemDefinition::Type(t) = def else {
            continue;
        };
        let td = &t.node;
        let name = td.name.node.to_string();
        match &td.kind {
            TypeKind::Enum(e) => {
                if let Some(v) = e.values.first() {
                    enum_first.insert(name, v.node.value.node.to_string());
                }
            }
            TypeKind::Union(u) => {
                let member = u
                    .members
                    .iter()
                    .map(|m| m.node.to_string())
                    .find(|n| !n.contains("Error"))
                    .or_else(|| u.members.first().map(|m| m.node.to_string()));
                if let Some(m) = member {
                    union_first.insert(name, m);
                }
            }
            TypeKind::Object(o) => {
                let impls: Vec<String> = o
                    .implements
                    .iter()
                    .map(|i| i.node.to_string())
                    .collect();
                object_implements.push((name, impls));
            }
            _ => {}
        }
    }
    for (obj, impls) in object_implements {
        for iface in impls {
            interface_impl.entry(iface).or_insert(obj.clone());
        }
    }
    DefaultContext {
        enum_first,
        union_first,
        interface_impl,
    }
}

fn root_names(doc: &ServiceDocument) -> (String, Option<String>, Option<String>) {
    for def in &doc.definitions {
        if let TypeSystemDefinition::Schema(s) = def {
            let q = s.node.query.as_ref().expect("schema has query root");
            return (
                q.node.to_string(),
                s.node.mutation.as_ref().map(|m| m.node.to_string()),
                s.node.subscription.as_ref().map(|m| m.node.to_string()),
            );
        }
    }
    panic!("no schema {{ query }} in SDL");
}

fn type_defs<'a>(doc: &'a ServiceDocument) -> impl Iterator<Item = &'a TypeDefinition> + 'a {
    doc.definitions.iter().filter_map(|d| {
        if let TypeSystemDefinition::Type(t) = d {
            Some(&t.node)
        } else {
            None
        }
    })
}

fn custom_scalars(doc: &ServiceDocument) -> HashSet<String> {
    let mut out = HashSet::new();
    for td in type_defs(doc) {
        if matches!(td.kind, TypeKind::Scalar) && !BUILTIN_SCALARS.contains(&td.name.node.as_str())
        {
            out.insert(td.name.node.to_string());
        }
    }
    out
}

fn parser_type_to_ref(ty: &ParsedType) -> TypeRef {
    let inner = match &ty.base {
        BaseType::Named(n) => TypeRef::Named(n.to_string().into()),
        BaseType::List(t) => TypeRef::List(Box::new(parser_type_to_ref(t))),
    };
    if ty.nullable {
        inner
    } else {
        TypeRef::NonNull(Box::new(inner))
    }
}

fn field_args(args: &[async_graphql::Positioned<InputValueDefinition>]) -> Vec<InputValue> {
    args.iter()
        .map(|a| {
            InputValue::new(
                a.node.name.node.to_string(),
                parser_type_to_ref(&a.node.ty.node),
            )
        })
        .collect()
}

fn make_field(
    type_name: &str,
    field: &FieldDefinition,
    return_ty: TypeRef,
    ctx: Arc<DefaultContext>,
    overrides: Arc<OverrideContext>,
) -> Field {
    let field_name = field.name.node.to_string();
    let key = format!("{type_name}.{field_name}");
    let fname = field_name.clone();
    let mut f = Field::new(field_name, return_ty.clone(), move |resolver_ctx| {
        let key = key.clone();
        let fname = fname.clone();
        let ctx = ctx.clone();
        let overrides = overrides.clone();
        let return_ty = return_ty.clone();
        FieldFuture::new(async move {
            // Overrides win over parent defaults (root query often has stub parent values).
            if let Some(v) = resolve_override(&key, &overrides, &resolver_ctx).await? {
                return Ok(Some(as_field_value(&return_ty, v, &ctx)));
            }
            if let Some(v) = field_from_parent(&resolver_ctx, &fname) {
                return Ok(Some(as_field_value(&return_ty, v, &ctx)));
            }
            Ok(default_for_type(&return_ty, &ctx).map(|v| as_field_value(&return_ty, v, &ctx)))
        })
    });
    for arg in field_args(&field.arguments) {
        f = f.argument(arg);
    }
    f
}

fn make_subscription_field(
    type_name: &str,
    field: &FieldDefinition,
    return_ty: TypeRef,
    overrides: Arc<OverrideContext>,
) -> SubscriptionField {
    let field_name = field.name.node.to_string();
    let key = format!("{type_name}.{field_name}");
    let mut f = SubscriptionField::new(field_name, return_ty, move |_resolver_ctx| {
        let key = key.clone();
        let overrides = overrides.clone();
        SubscriptionFieldFuture::new(async move {
            overrides.subscription_stream(&key).await
        })
    });
    for arg in field_args(&field.arguments) {
        f = f.argument(arg);
    }
    f
}

fn default_for_type(ty: &TypeRef, ctx: &DefaultContext) -> Option<Value> {
    if !matches!(ty, TypeRef::NonNull(_)) {
        return Some(Value::Null);
    }
    let ty = match ty {
        TypeRef::NonNull(inner) => inner.as_ref(),
        other => other,
    };
    match ty {
        TypeRef::List(_) => Some(Value::List(vec![])),
        TypeRef::Named(name) => default_for_named(name, ctx),
        TypeRef::NonNull(inner) => default_for_type(inner, ctx),
    }
}

fn field_from_parent(ctx: &async_graphql::dynamic::ResolverContext<'_>, name: &str) -> Option<Value> {
    if let Ok(map) = ctx
        .parent_value
        .try_downcast_ref::<IndexMap<Name, Value>>()
    {
        return map.get(&Name::new(name)).cloned();
    }
    None
}

fn list_element_type(ty: &TypeRef) -> &TypeRef {
    match ty {
        TypeRef::List(inner) => inner.as_ref(),
        TypeRef::NonNull(inner) => list_element_type(inner.as_ref()),
        other => other,
    }
}

fn as_field_value(ty: &TypeRef, value: Value, ctx: &DefaultContext) -> FieldValue<'static> {
    match value {
        Value::Object(map) => object_field_value(ty, map, ctx),
        Value::List(items) => {
            let elem_ty = list_element_type(ty);
            let list: Vec<FieldValue<'static>> = items
                .into_iter()
                .map(|item| match item {
                    Value::Object(map) => object_field_value(elem_ty, map, ctx),
                    other => FieldValue::value(other),
                })
                .collect();
            FieldValue::list(list)
        }
        other => FieldValue::value(other),
    }
}

fn object_field_value(
    ty: &TypeRef,
    map: IndexMap<Name, Value>,
    ctx: &DefaultContext,
) -> FieldValue<'static> {
    let type_name = ty.type_name();
    let concrete = ctx.union_first.get(type_name).cloned();
    let fv = FieldValue::owned_any(map);
    if let Some(c) = concrete {
        fv.with_type(c)
    } else {
        fv
    }
}

fn wrap_value(ty: &TypeRef, value: Value, ctx: &DefaultContext) -> FieldValue<'static> {
    let type_name = ty.type_name();
    as_field_value(ty, value, ctx)
}

fn default_for_named(name: &str, ctx: &DefaultContext) -> Option<Value> {
    match name {
        "String" | "ID" | "ContentHash" | "NodeHash" => Some(Value::from("")),
        "Int" | "Uint" => Some(Value::from(0)),
        "Float" => Some(Value::from(0.0)),
        "Boolean" => Some(Value::from(false)),
        "Time" => Some(Value::from("1970-01-01T00:00:00Z")),
        _ if ctx.enum_first.contains_key(name) => {
            Some(Value::Enum(Name::new(ctx.enum_first[name].clone())))
        }
        _ if ctx.union_first.contains_key(name) => {
            let member = &ctx.union_first[name];
            let mut map = IndexMap::new();
            map.insert(Name::new("__typename"), Value::from(member.clone()));
            Some(Value::Object(map))
        }
        _ => Some(Value::Object(IndexMap::new())),
    }
}

fn enums(doc: &ServiceDocument) -> Vec<async_graphql::dynamic::Enum> {
    let mut out = Vec::new();
    for td in type_defs(doc) {
        if let TypeKind::Enum(e) = &td.kind {
            let mut en = async_graphql::dynamic::Enum::new(td.name.node.to_string());
            for v in &e.values {
                en = en.item(async_graphql::dynamic::EnumItem::new(
                    v.node.value.node.to_string(),
                ));
            }
            out.push(en);
        }
    }
    out
}

fn input_objects(doc: &ServiceDocument) -> Vec<InputObject> {
    let mut out = Vec::new();
    for td in type_defs(doc) {
        if let TypeKind::InputObject(io) = &td.kind {
            let mut obj = InputObject::new(td.name.node.to_string());
            for f in &io.fields {
                obj = obj.field(InputValue::new(
                    f.node.name.node.to_string(),
                    parser_type_to_ref(&f.node.ty.node),
                ));
            }
            out.push(obj);
        }
    }
    out
}

fn interfaces(doc: &ServiceDocument) -> Vec<Interface> {
    let mut out = Vec::new();
    for td in type_defs(doc) {
        if let TypeKind::Interface(iface) = &td.kind {
            let type_name = td.name.node.to_string();
            let mut i = Interface::new(type_name);
            for f in &iface.fields {
                let ty = parser_type_to_ref(&f.node.ty.node);
                i = i.field(InterfaceField::new(f.node.name.node.to_string(), ty));
            }
            out.push(i);
        }
    }
    out
}

fn unions(doc: &ServiceDocument) -> Vec<Union> {
    let mut out = Vec::new();
    for td in type_defs(doc) {
        if let TypeKind::Union(u) = &td.kind {
            let mut union = Union::new(td.name.node.to_string());
            for m in &u.members {
                union = union.possible_type(m.node.to_string());
            }
            out.push(union);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overrides::OverrideContext;
    use reqwest::Client;

    #[test]
    fn warp_sdl_parses_and_builds() {
        let overrides = OverrideContext::new(
            Client::new(),
            "http://127.0.0.1:8081".into(),
            String::new(),
        );
        build_warp_schema(overrides).expect("schema should build");
    }

    async fn exec_query(schema: &Schema, query: &str) -> serde_json::Value {
        let vars = serde_json::json!({"requestContext": {"clientContext": {}, "osContext": {}}});
        let req =
            async_graphql::Request::new(query).variables(async_graphql::Variables::from_json(vars));
        let res = schema.execute(req).await;
        let body = res.into_result().expect("no graphql errors");
        serde_json::to_value(&body.data).expect("serialize")
    }

    #[tokio::test]
    async fn get_user_override_matches_client_query() {
        unsafe {
            std::env::set_var("WARP_SERVER_TOKEN", "t0ken");
        }
        let overrides = OverrideContext::new(
            Client::new(),
            "http://127.0.0.1:8081".into(),
            "t0ken".into(),
        );
        let schema = build_warp_schema(overrides).expect("schema");
        let data = exec_query(&schema, crate::graphql_queries::GET_USER_CLIENT).await;
        let user = &data["user"];
        assert_eq!(user["principalType"], "USER");
        assert_eq!(user["user"]["profile"]["uid"], "owner");
        assert_eq!(user["user"]["llms"]["agentMode"]["defaultId"], "rwx-claude");
        assert_eq!(user["user"]["aiCreditAvailability"]["available"], true);
        assert!(user["user"]["workspaces"].as_array().unwrap().len() >= 1);
    }

    #[tokio::test]
    async fn get_workspaces_metadata_query_succeeds() {
        let overrides = OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let _ = exec_query(&schema, crate::graphql_queries::GET_WORKSPACES_METADATA).await;
    }

    #[tokio::test]
    async fn get_cloud_environments_override() {
        unsafe {
            std::env::set_var("WARP_ENVIRONMENTS", "web=o/web");
        }
        assert_eq!(crate::environments::environments()[0].name, "web");
        let overrides = OverrideContext::new(Client::new(), "http://127.0.0.1:8081".into(), String::new());
        let schema = build_warp_schema(overrides).expect("schema");
        let q = r#"query { getCloudEnvironments(requestContext: { clientContext: {}, osContext: {} }) { __typename ... on GetCloudEnvironmentsOutput { cloudEnvironments { uid config { name } } } } }"#;
        let vars = serde_json::json!({});
        let req = async_graphql::Request::new(q).variables(async_graphql::Variables::from_json(vars));
        let res = schema.execute(req).await;
        let data = serde_json::to_value(&res.into_result().expect("no errors").data).expect("json");
        let envs = data["getCloudEnvironments"]["cloudEnvironments"]
            .as_array()
            .expect("envs");
        assert_eq!(envs[0]["uid"], crate::environments::environments()[0].uid);
        assert_eq!(envs[0]["config"]["name"], "web");
    }
}