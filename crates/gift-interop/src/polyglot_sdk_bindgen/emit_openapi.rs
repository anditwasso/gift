//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::type_naming::{ParsedType, parse_gift_type, to_pascal_case, to_snake_case};
use super::{ContractField, ContractIr, TypeDeclKind};

// ============================================================================
// 1. OpenAPI 3.1.0 JSON Emitter
// ============================================================================

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn openapi_schema_for_type(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Int | ParsedType::Duration => {
            "{\"type\": \"integer\", \"format\": \"int64\"}".to_string()
        }
        ParsedType::UInt => {
            "{\"type\": \"integer\", \"format\": \"int64\", \"minimum\": 0}".to_string()
        }
        ParsedType::Float => "{\"type\": \"number\", \"format\": \"double\"}".to_string(),
        ParsedType::Decimal => "{\"type\": \"string\", \"format\": \"decimal\"}".to_string(),
        ParsedType::Bool => "{\"type\": \"boolean\"}".to_string(),
        ParsedType::Str => "{\"type\": \"string\"}".to_string(),
        ParsedType::Bytes => "{\"type\": \"string\", \"contentEncoding\": \"base64\"}".to_string(),
        ParsedType::Unit => "{\"type\": \"null\"}".to_string(),
        ParsedType::Option(inner) => format!(
            "{{\"oneOf\": [{}, {{\"type\": \"null\"}}]}}",
            openapi_schema_for_type(inner, known_types)
        ),
        ParsedType::List(inner) => format!(
            "{{\"type\": \"array\", \"items\": {}}}",
            openapi_schema_for_type(inner, known_types)
        ),
        ParsedType::Map(_, val) => format!(
            "{{\"type\": \"object\", \"additionalProperties\": {}}}",
            openapi_schema_for_type(val, known_types)
        ),
        ParsedType::Result(ok_ty, err_ty) => format!(
            "{{\"oneOf\": [{{\"type\": \"object\", \"properties\": {{\"ok\": {}}}, \"required\": [\"ok\"]}}, {{\"type\": \"object\", \"properties\": {{\"err\": {}}}, \"required\": [\"err\"]}}]}}",
            openapi_schema_for_type(ok_ty, known_types),
            openapi_schema_for_type(err_ty, known_types)
        ),
        ParsedType::Fn { params, ret } => {
            let param_schemas: Vec<String> = params
                .iter()
                .map(|p| openapi_schema_for_type(p, known_types))
                .collect();
            format!(
                "{{\"type\": \"object\", \"x-gift-type\": \"fn\", \"x-gift-params\": [{}], \"x-gift-return\": {}}}",
                param_schemas.join(", "),
                openapi_schema_for_type(ret, known_types)
            )
        }
        ParsedType::Generic(_) => "{}".to_string(),
        ParsedType::Named(name) => {
            if known_types.contains(name) {
                format!(
                    "{{\"$ref\": {}}}",
                    escape_json_str(&format!("#/components/schemas/{}", name))
                )
            } else {
                format!(
                    "{{\"type\": \"string\", \"x-gift-type\": {}}}",
                    escape_json_str(name)
                )
            }
        }
    }
}

fn build_openapi_object_schema(
    fields: &[ContractField],
    generics: &[String],
    known_types: &BTreeSet<String>,
) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("        \"type\": \"object\",\n");
    s.push_str("        \"additionalProperties\": false,\n");
    s.push_str("        \"properties\": {");
    if !fields.is_empty() {
        s.push('\n');
        for (idx, field) in fields.iter().enumerate() {
            let parsed = parse_gift_type(&field.gift_type, generics);
            let field_schema = openapi_schema_for_type(&parsed, known_types);
            let comma = if idx + 1 < fields.len() { "," } else { "" };
            let _ = writeln!(
                s,
                "          {}: {}{}",
                escape_json_str(&field.name),
                field_schema,
                comma
            );
        }
        s.push_str("        }");
    } else {
        s.push('}');
    }
    if !fields.is_empty() {
        s.push_str(",\n        \"required\": [");
        for (idx, field) in fields.iter().enumerate() {
            if idx > 0 {
                s.push_str(", ");
            }
            s.push_str(&escape_json_str(&field.name));
        }
        s.push(']');
    }
    s.push_str("\n      }");
    s
}

pub(super) fn emit_openapi_3_1_json(ir: &ContractIr, known_types: &BTreeSet<String>) -> String {
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    let mut schemas: BTreeMap<String, String> = BTreeMap::new();

    // User-defined types
    for ty in &ir.types {
        match ty.kind {
            TypeDeclKind::Struct => {
                schemas.insert(
                    ty.name.clone(),
                    build_openapi_object_schema(&ty.members, &[], known_types),
                );
            }
            TypeDeclKind::Enum => {
                let mut enum_json = String::new();
                enum_json.push_str("{\n        \"type\": \"string\",\n        \"enum\": [");
                for (idx, variant) in ty.members.iter().enumerate() {
                    if idx > 0 {
                        enum_json.push_str(", ");
                    }
                    enum_json.push_str(&escape_json_str(&variant.name));
                }
                enum_json.push_str("]\n      }");
                schemas.insert(ty.name.clone(), enum_json);
            }
        }
    }

    // Designs: State schemas + Event request schemas + Event POST paths
    for design in &ir.designs {
        let state_schema_name = format!("{}State", design.name);
        schemas.insert(
            state_schema_name.clone(),
            build_openapi_object_schema(&design.states, &[], known_types),
        );

        let design_slug = to_snake_case(&design.name);
        for ev in &design.events {
            let req_schema_name = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            schemas.insert(
                req_schema_name.clone(),
                build_openapi_object_schema(&ev.params, &[], known_types),
            );

            let endpoint = format!(
                "/designs/{}/events/{}",
                design_slug,
                to_snake_case(&ev.name)
            );
            let op_id = format!("{}_{}", design.name, ev.name);
            let summary = format!("Dispatch {} event on {}", ev.name, design.name);
            let guard_extra = match &ev.guard {
                Some(g) => format!(",\n        \"x-gift-guard\": {}", escape_json_str(g)),
                None => String::new(),
            };

            let path_body = format!(
                "{{\n      \"post\": {{\n        \"operationId\": {},\n        \"summary\": {},\n        \"tags\": [{}]{},\n        \"requestBody\": {{\n          \"required\": true,\n          \"content\": {{\n            \"application/json\": {{\n              \"schema\": {{\"$ref\": {}}}\n            }}\n          }}\n        }},\n        \"responses\": {{\n          \"200\": {{\n            \"description\": {},\n            \"content\": {{\n              \"application/json\": {{\n                \"schema\": {{\"$ref\": {}}}\n              }}\n            }}\n          }}\n        }}\n      }}\n    }}",
                escape_json_str(&op_id),
                escape_json_str(&summary),
                escape_json_str(&design.name),
                guard_extra,
                escape_json_str(&format!("#/components/schemas/{}", req_schema_name)),
                escape_json_str(&format!("Updated {} state", design.name)),
                escape_json_str(&format!("#/components/schemas/{}", state_schema_name)),
            );
            paths.insert(endpoint, path_body);
        }
    }

    // Functions: Request/Response schemas + Function POST paths
    for func in &ir.functions {
        let pascal_fn = to_pascal_case(&func.name);
        let req_schema_name = format!("{}Request", pascal_fn);
        let resp_schema_name = format!("{}Response", pascal_fn);

        schemas.insert(
            req_schema_name.clone(),
            build_openapi_object_schema(&func.params, &func.generics, known_types),
        );

        let ret_fields = vec![ContractField {
            name: "result".to_string(),
            gift_type: func.return_type.clone(),
        }];
        schemas.insert(
            resp_schema_name.clone(),
            build_openapi_object_schema(&ret_fields, &func.generics, known_types),
        );

        let endpoint = format!("/functions/{}", to_snake_case(&func.name));
        let op_id = format!("fn_{}", to_snake_case(&func.name));
        let summary = format!("Invoke Gift function {}", func.name);

        let path_body = format!(
            "{{\n      \"post\": {{\n        \"operationId\": {},\n        \"summary\": {},\n        \"tags\": [\"Functions\"],\n        \"requestBody\": {{\n          \"required\": true,\n          \"content\": {{\n            \"application/json\": {{\n              \"schema\": {{\"$ref\": {}}}\n            }}\n          }}\n        }},\n        \"responses\": {{\n          \"200\": {{\n            \"description\": {},\n            \"content\": {{\n              \"application/json\": {{\n                \"schema\": {{\"$ref\": {}}}\n              }}\n            }}\n          }}\n        }}\n      }}\n    }}",
            escape_json_str(&op_id),
            escape_json_str(&summary),
            escape_json_str(&format!("#/components/schemas/{}", req_schema_name)),
            escape_json_str(&format!("Result of {}", func.name)),
            escape_json_str(&format!("#/components/schemas/{}", resp_schema_name)),
        );
        paths.insert(endpoint, path_body);
    }

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"openapi\": \"3.1.0\",\n");
    out.push_str("  \"info\": {\n");
    let _ = writeln!(
        out,
        "    \"title\": {},",
        escape_json_str(&format!("{} API", ir.project_name))
    );
    out.push_str("    \"version\": \"1.0.0\",\n");
    out.push_str("    \"x-gift-generator\": \"giftc bindgen\"\n");
    out.push_str("  },\n");

    // Emit paths
    out.push_str("  \"paths\": {");
    if !paths.is_empty() {
        out.push('\n');
        let total = paths.len();
        for (idx, (endpoint, body)) in paths.into_iter().enumerate() {
            let comma = if idx + 1 < total { "," } else { "" };
            let _ = writeln!(out, "    {}: {}{}", escape_json_str(&endpoint), body, comma);
        }
        out.push_str("  },\n");
    } else {
        out.push_str("},\n");
    }

    // Emit components.schemas
    out.push_str("  \"components\": {\n");
    out.push_str("    \"schemas\": {");
    if !schemas.is_empty() {
        out.push('\n');
        let total = schemas.len();
        for (idx, (schema_name, schema_body)) in schemas.into_iter().enumerate() {
            let comma = if idx + 1 < total { "," } else { "" };
            let _ = writeln!(
                out,
                "      {}: {}{}",
                escape_json_str(&schema_name),
                schema_body,
                comma
            );
        }
        out.push_str("    }\n");
    } else {
        out.push_str("}\n");
    }
    out.push_str("  }\n");
    out.push_str("}\n");
    out
}
