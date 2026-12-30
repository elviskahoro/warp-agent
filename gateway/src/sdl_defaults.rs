//! SDL-driven default output values and minimal mutation inputs (parity with Python `gen_schema.default`).

use std::collections::{HashMap, HashSet};

use async_graphql::parser::parse_schema;
use async_graphql::parser::types::{
    BaseType, FieldDefinition, InputValueDefinition, ServiceDocument, TypeDefinition, TypeKind,
    TypeSystemDefinition,
};
use async_graphql::parser::types::Type as ParsedType;
use async_graphql::dynamic::TypeRef;
use async_graphql::{Name, Value};
use indexmap::IndexMap;

const SDL: &str = include_str!("../schema/warp_schema.graphql");
const BUILTIN_SCALARS: &[&str] = &["String", "Int", "Float", "Boolean", "ID"];

#[derive(Clone)]
pub struct FieldMeta {
    pub name: String,
    pub ty: TypeRef,
    pub has_args: bool,
}

#[derive(Clone)]
pub struct SdlDefaults {
    pub enum_first: HashMap<String, String>,
    pub union_first: HashMap<String, String>,
    pub interface_impl: HashMap<String, String>,
    object_fields: HashMap<String, Vec<FieldMeta>>,
    input_fields: HashMap<String, Vec<(String, ParsedType)>>,
    root_query_returns: HashMap<String, String>,
    root_mutation_returns: HashMap<String, String>,
    root_query_args: HashMap<String, Vec<(String, Option<String>)>>,
    root_mutation_args: HashMap<String, Vec<(String, Option<String>)>>,
}

impl SdlDefaults {
    pub fn from_sdl(sdl: &str) -> Self {
        let doc = parse_schema(sdl).expect("warp_schema.graphql must parse");
        Self::from_doc(&doc)
    }

    pub fn embedded() -> &'static Self {
        static INSTANCE: std::sync::OnceLock<SdlDefaults> = std::sync::OnceLock::new();
        INSTANCE.get_or_init(|| Self::from_sdl(SDL))
    }

    fn from_doc(doc: &ServiceDocument) -> Self {
        let mut enum_first = HashMap::new();
        let mut union_first = HashMap::new();
        let mut interface_impl: HashMap<String, String> = HashMap::new();
        let mut object_fields = HashMap::new();
        let mut input_fields = HashMap::new();
        let mut object_implements: Vec<(String, Vec<String>)> = Vec::new();
        let mut root_query_returns = HashMap::new();
        let mut root_mutation_returns = HashMap::new();
        let mut root_query_args = HashMap::new();
        let mut root_mutation_args = HashMap::new();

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
                    object_implements.push((name.clone(), impls));
                    let fields: Vec<FieldMeta> = o
                        .fields
                        .iter()
                        .map(|f| FieldMeta {
                            name: f.node.name.node.to_string(),
                            ty: parser_type_to_ref(&f.node.ty.node),
                            has_args: !f.node.arguments.is_empty(),
                        })
                        .collect();
                    object_fields.insert(name.clone(), fields);
                    if name == "RootQuery" {
                        for f in &o.fields {
                            let fname = f.node.name.node.to_string();
                            let ret = named_outer(&f.node.ty.node);
                            root_query_returns.insert(fname.clone(), ret);
                            root_query_args.insert(fname, field_args(&f.node));
                        }
                    }
                    if name == "RootMutation" {
                        for f in &o.fields {
                            let fname = f.node.name.node.to_string();
                            let ret = named_outer(&f.node.ty.node);
                            root_mutation_returns.insert(fname.clone(), ret);
                            root_mutation_args.insert(fname, field_args(&f.node));
                        }
                    }
                }
                TypeKind::InputObject(io) => {
                    let fields: Vec<(String, ParsedType)> = io
                        .fields
                        .iter()
                        .map(|f| {
                            (
                                f.node.name.node.to_string(),
                                f.node.ty.node.clone(),
                            )
                        })
                        .collect();
                    input_fields.insert(name, fields);
                }
                _ => {}
            }
        }
        for (obj, impls) in object_implements {
            for iface in impls {
                interface_impl.entry(iface).or_insert(obj.clone());
            }
        }
        Self {
            enum_first,
            union_first,
            interface_impl,
            object_fields,
            input_fields,
            root_query_returns,
            root_mutation_returns,
            root_query_args,
            root_mutation_args,
        }
    }

    /// Default output `Value` for a named GraphQL type (object, union, enum, scalar).
    pub fn value_for_type(&self, type_name: &str) -> Value {
        let mut stack = HashSet::new();
        self.value_for_type_inner(type_name, &mut stack)
            .unwrap_or(Value::Null)
    }

    /// Success-member default for a root query/mutation field's return union.
    pub fn root_field_value(&self, root: &str, field: &str) -> Option<Value> {
        let map = if root == "RootQuery" {
            &self.root_query_returns
        } else {
            &self.root_mutation_returns
        };
        let union_name = map.get(field)?;
        self.value_for_type_ref_non_null(union_name)
    }

    pub fn mutation_output_default(&self, field: &str) -> Value {
        if let Some(v) = self.root_field_value("RootMutation", field) {
            return v;
        }
        Value::Object(IndexMap::new())
    }

    /// Minimal JSON variables for executing `field` on `RootMutation` or `RootQuery` (for smoke tests).
    pub fn smoke_variables(&self, root: &str, field: &str) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        let rc = serde_json::json!({ "clientContext": {}, "osContext": {} });
        let args = if root == "RootQuery" {
            self.root_query_args.get(field)
        } else {
            self.root_mutation_args.get(field)
        };
        let Some(args) = args else {
            return serde_json::Value::Object(out);
        };
        for arg in args {
            match arg.0.as_str() {
                "requestContext" => {
                    out.insert("requestContext".into(), rc.clone());
                }
                "input" => {
                    if let Some(input_ty) = arg.1.as_deref() {
                        out.insert(
                            "input".into(),
                            self.minimal_input_json(input_ty),
                        );
                    }
                }
                "continueUrl" => {
                    out.insert(
                        "continueUrl".into(),
                        serde_json::Value::String("https://example.com".into()),
                    );
                }
                "sortBy" => {}
                other => {
                    out.insert(other.to_string(), serde_json::Value::Null);
                }
            }
        }
        serde_json::Value::Object(out)
    }

    fn minimal_input_json(&self, type_name: &str) -> serde_json::Value {
        let mut stack = HashSet::new();
        serde_json::Value::Object(self.minimal_input_map(type_name, &mut stack))
    }

    fn minimal_input_map(
        &self,
        type_name: &str,
        stack: &mut HashSet<String>,
    ) -> serde_json::Map<String, serde_json::Value> {
        if !stack.insert(type_name.to_string()) {
            return serde_json::Map::new();
        }
        let mut map = serde_json::Map::new();
        let Some(fields) = self.input_fields.get(type_name) else {
            stack.remove(type_name);
            return map;
        };
        for (fname, pty) in fields {
            if pty.nullable {
                continue;
            }
            map.insert(fname.clone(), self.minimal_input_value(pty, stack));
        }
        stack.remove(type_name);
        map
    }

    fn minimal_input_value(
        &self,
        pty: &ParsedType,
        stack: &mut HashSet<String>,
    ) -> serde_json::Value {
        if pty.nullable {
            return serde_json::Value::Null;
        }
        match &pty.base {
            BaseType::List(inner) => {
                serde_json::Value::Array(vec![self.minimal_input_value(inner, stack)])
            }
            BaseType::Named(name) => match name.as_str() {
                "String" | "ID" | "ContentHash" | "NodeHash" => {
                    serde_json::Value::String("embedded".into())
                }
                "Int" | "Uint" => serde_json::Value::Number(0.into()),
                "Float" => serde_json::json!(0.0),
                "Boolean" => serde_json::Value::Bool(false),
                "Time" => serde_json::Value::String("1970-01-01T00:00:00Z".into()),
                n if self.enum_first.contains_key(n) => {
                    serde_json::Value::String(self.enum_first[n].clone())
                }
                n if self.input_fields.contains_key(n) => serde_json::Value::Object(
                    self.minimal_input_map(n, stack),
                ),
                _ => serde_json::Value::String("embedded".into()),
            },
        }
    }

    fn value_for_type_ref_non_null(&self, type_name: &str) -> Option<Value> {
        let mut stack = HashSet::new();
        self.value_for_type_inner(type_name, &mut stack)
    }

    fn value_for_type_inner(&self, type_name: &str, stack: &mut HashSet<String>) -> Option<Value> {
        if !stack.insert(type_name.to_string()) {
            return Some(Value::Null);
        }
        let v = self.scalar_or_enum(type_name).or_else(|| {
            if self.union_first.contains_key(type_name) {
                let member = self.union_first[type_name].clone();
                let mut inner = self.build_object(&member, stack)?;
                inner.insert(Name::new("__typename"), Value::from(member));
                Some(Value::Object(inner))
            } else if self.object_fields.contains_key(type_name) {
                let mut map = self.build_object(type_name, stack)?;
                map.insert(
                    Name::new("__typename"),
                    Value::from(type_name.to_string()),
                );
                Some(Value::Object(map))
            } else if let Some(impl_ty) = self.interface_impl.get(type_name).cloned() {
                self.value_for_type_inner(&impl_ty, stack)
            } else {
                Some(Value::Object(IndexMap::new()))
            }
        });
        stack.remove(type_name);
        v
    }

    fn build_object(&self, type_name: &str, stack: &mut HashSet<String>) -> Option<IndexMap<Name, Value>> {
        let fields = self.object_fields.get(type_name)?;
        let mut map = IndexMap::new();
        for f in fields {
            if f.has_args {
                continue;
            }
            if let Some(v) = self.default_for_type_ref(&f.ty, stack) {
                map.insert(Name::new(&f.name), v);
            }
        }
        Some(map)
    }

    fn default_for_type_ref(&self, ty: &TypeRef, stack: &mut HashSet<String>) -> Option<Value> {
        match ty {
            TypeRef::NonNull(inner) => match inner.as_ref() {
                TypeRef::List(_) => Some(Value::List(vec![])),
                _ => self.default_for_type_ref(inner, stack),
            },
            TypeRef::List(_) => Some(Value::List(vec![])),
            TypeRef::Named(name) => {
                let n = name.to_string();
                self.scalar_or_enum(&n).or_else(|| {
                    if self.union_first.contains_key(&n) {
                        let member = self.union_first[&n].clone();
                        let mut inner = self.build_object(&member, stack)?;
                        inner.insert(Name::new("__typename"), Value::from(member));
                        Some(Value::Object(inner))
                    } else if self.object_fields.contains_key(&n) {
                        let mut map = self.build_object(&n, stack)?;
                        map.insert(Name::new("__typename"), Value::from(n.clone()));
                        Some(Value::Object(map))
                    } else if let Some(impl_ty) = self.interface_impl.get(&n).cloned() {
                        self.value_for_type_inner(&impl_ty, stack)
                    } else {
                        Some(Value::Object(IndexMap::new()))
                    }
                })
            }
        }
    }

    fn scalar_or_enum(&self, name: &str) -> Option<Value> {
        match name {
            "String" | "ID" | "ContentHash" | "NodeHash" => Some(Value::from("")),
            "Int" | "Uint" => Some(Value::from(0)),
            "Float" => Some(Value::from(0.0)),
            "Boolean" => Some(Value::from(false)),
            "Time" => Some(Value::from("1970-01-01T00:00:00Z")),
            _ if self.enum_first.contains_key(name) => {
                Some(Value::Enum(Name::new(self.enum_first[name].clone())))
            }
            _ => None,
        }
    }
}

fn named_outer(pty: &ParsedType) -> String {
    let mut current = pty;
    loop {
        match &current.base {
            BaseType::Named(n) => return n.to_string(),
            BaseType::List(inner) => current = inner,
        }
    }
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

fn field_args(field: &FieldDefinition) -> Vec<(String, Option<String>)> {
    field
        .arguments
        .iter()
        .map(|a| {
            let an = a.node.name.node.to_string();
            let input_ty = if an == "input" {
                Some(named_outer(&a.node.ty.node))
            } else {
                None
            };
            (an, input_ty)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_user_result_default() {
        let sdl = SdlDefaults::embedded();
        let v = sdl.root_field_value("RootQuery", "user").expect("user");
        let Value::Object(map) = v else {
            panic!("object");
        };
        assert!(map.contains_key(&Name::new("__typename")));
    }

    #[test]
    fn minimal_create_agent_task_input() {
        let sdl = SdlDefaults::embedded();
        let v = sdl.smoke_variables("RootMutation", "createAgentTask");
        assert!(v.get("input").is_some());
    }
}