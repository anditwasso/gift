// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(INTEROP-LIFTER-SHADOW-50DIM)
//!
//! Wave Z Track 7 — Orthogonal Interop, Lifter, Shadow-Diff, Monotonic ABI, and
//! Zero-Unwind Panic Firewall for Gift v1 (`gift-v1-frontend`).
//!
//! Covers orthogonal dimensions **#35–#38** with **+0 new language keywords**,
//! `#![forbid(unsafe_code)]`, zero floating-point types or operations, and strictly
//! deterministic `BTreeMap`/`BTreeSet` collections (zero unordered hash maps/sets, zero
//! linear scan lookups).
//!
//! ## Locked World-SOTA Minimal Pareto-Optimal Designs (#35–#38)
//!
//! ### #35 Legacy Codebase Lifter (`giftc lift`)
//!
//!   **Objective**: Enable zero-rewrite brownfield adoption from Rust structs, SQL DDL,
//!   OpenAPI JSON schemas, and Protobuf messages without adding syntax or keywords.
//!
//!   **Pareto-Optimal Architecture**: Single-pass deterministic parsers lower all four
//!   legacy ingress formats (`LiftSourceKind::{RustStruct, SqlDdl, OpenApiJson, Protobuf}`)
//!   into one canonical `LiftedType` IR, then emit ADR-074-compliant Gift `type` records,
//!   `port` contracts, and typed `decide(...)` holes (zero `@` attributes, +0 keywords).
//!
//!   **Safety Invariants**: Legacy floats (`f32`/`f64`/`FLOAT`/`DOUBLE`/`number`) are lifted
//!   to exact fixed-point `Decimal` with an explicit audit warning; sensitive/PII field names
//!   are automatically wrapped in `Secret<T>` when enabled.
//!
//! ### #36 Production Shadow-Diff Structural Comparator
//!
//!   **Objective**: Prove behavioral equivalence between a legacy service and its Gift
//!   replacement over live/replayed `GFTREC01` streams before production cutover, with zero
//!   secret/PII leakage into diff artifacts.
//!
//!   **Pareto-Optimal Architecture**: Indexes legacy and Gift `ShadowRecord` streams by
//!   `(stream_id, sequence)` in `BTreeMap` (O(log n), zero linear scans), redacts every
//!   declared or heuristic `Secret`/PII field via domain-separated SHA-256 digests prior to
//!   comparison and reporting, and mints a cryptographically-bound `CutoverCertificate`
//!   **if and only if** `divergences.is_empty()` and `matched_records > 0`.
//!
//! ### #37 C Header (`.h`) & Versioned WIT Monotonic ABI Evolution Gate
//!
//!   **Objective**: Guarantee zero-drift polyglot FFI (C11 + Wasm Component Model WIT) and
//!   mechanically forbid ABI-breaking releases.
//!
//!   **Pareto-Optimal Architecture**: One canonical `AbiExportSchema` generates both C11 `.h`
//!   and versioned WIT (`package gift:<pkg>@<major>.<minor>.<patch>;`) from a single source
//!   of truth. `verify_monotonic_abi_evolution` enforces additive-only evolution (same major,
//!   non-regressing minor/patch, preserved record field prefix/types, preserved enum variant
//!   tags/payloads, preserved function signatures), emitting `E-ABI-BREAKING-CHANGE` on any
//!   violation.
//!
//! ### #38 Cross-Language Zero-Unwind Panic Firewall
//!
//!   **Objective**: Make cross-language undefined behavior from Rust panics unwinding across
//!   `extern "C"` or WIT boundaries structurally impossible while preventing panic-payload
//!   information leaks.
//!
//!   **Pareto-Optimal Architecture**: Every exported boundary is wrapped in
//!   `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))`, dropping arbitrary panic
//!   payloads inside the Rust boundary and folding all outcomes into a fixed, payload-free
//!   `#[repr(i32)]` `FfiErrorCode`. Provides both safe runtime `firewall_execute(...)` and
//!   deterministic Rust 2024 C-ABI + WIT shim codegen (`emit_zero_unwind_ffi_shim`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::panic::{self, AssertUnwindSafe, UnwindSafe};

use serde_json::Value;
use sha2::{Digest, Sha256};

// ============================================================================
// Shared Constants & Diagnostic Codes
// ============================================================================

/// Canonical replay stream header magic for Gift shadow-diff recordings.
pub const GFTREC01_MAGIC: &str = "GFTREC01";

/// Redaction marker prefix used whenever `Secret`/PII values are compared or reported.
pub const REDACTED_PREFIX: &str = "<REDACTED:SECRET:sha256:";

/// Diagnostic code emitted when an ABI evolution breaks monotonic compatibility.
pub const ERR_ABI_BREAKING_CHANGE: &str = "E-ABI-BREAKING-CHANGE";

/// Diagnostic code emitted when a shadow-diff stream contains non-zero structural divergence.
pub const ERR_SHADOW_NONZERO_DIVERGENCE: &str = "E-SHADOW-NONZERO-DIVERGENCE";

/// Diagnostic code emitted when a shadow-diff record lacks the `GFTREC01` magic header.
pub const ERR_SHADOW_INVALID_MAGIC: &str = "E-SHADOW-INVALID-MAGIC";

// ============================================================================
// #35 Legacy Codebase Lifter (`giftc lift`)
// ============================================================================

/// Supported brownfield source formats for `giftc lift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LiftSourceKind {
    RustStruct,
    SqlDdl,
    OpenApiJson,
    Protobuf,
}

impl fmt::Display for LiftSourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RustStruct => f.write_str("RustStruct"),
            Self::SqlDdl => f.write_str("SqlDdl"),
            Self::OpenApiJson => f.write_str("OpenApiJson"),
            Self::Protobuf => f.write_str("Protobuf"),
        }
    }
}

/// Configuration controlling deterministic `giftc lift` skeleton emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftOptions {
    /// Target Gift module name (ASCII identifier, e.g., `orders_legacy`).
    pub module_name: String,
    /// Whether to emit a `port` boundary contract for each lifted type.
    pub emit_port_contract: bool,
    /// Whether to automatically wrap PII/secret-named fields in `Secret<T>`.
    pub wrap_sensitive_as_secret: bool,
}

impl Default for LiftOptions {
    fn default() -> Self {
        Self {
            module_name: String::from("lifted_legacy"),
            emit_port_contract: true,
            wrap_sensitive_as_secret: true,
        }
    }
}

/// Single normalized field extracted from a legacy schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftedField {
    pub name: String,
    pub gift_type: String,
    pub legacy_type: String,
    pub is_secret: bool,
    pub is_optional: bool,
}

/// Single normalized record extracted from a legacy schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftedType {
    pub name: String,
    pub fields: Vec<LiftedField>,
}

/// Deterministic output of `lift_to_gift_skeleton`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftedSkeleton {
    pub source_kind: LiftSourceKind,
    pub module_name: String,
    pub types: Vec<LiftedType>,
    pub gift_source: String,
    pub decide_hole_count: usize,
    pub warnings: Vec<String>,
}

/// Structured errors from `giftc lift`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiftError {
    EmptyInput,
    InvalidModuleName(String),
    ParseFailure {
        kind: LiftSourceKind,
        detail: String,
    },
    NoEntitiesFound(LiftSourceKind),
}

impl fmt::Display for LiftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("E-LIFT-EMPTY-INPUT: legacy source input is empty"),
            Self::InvalidModuleName(name) => {
                write!(f, "E-LIFT-INVALID-MODULE: invalid module name '{name}'")
            }
            Self::ParseFailure { kind, detail } => {
                write!(f, "E-LIFT-PARSE-FAILED ({kind}): {detail}")
            }
            Self::NoEntitiesFound(kind) => {
                write!(f, "E-LIFT-NO-ENTITIES: no schemas found in {kind} input")
            }
        }
    }
}

/// Deterministically lifts a legacy schema (`RustStruct`, `SqlDdl`, `OpenApiJson`, or
/// `Protobuf`) into ADR-074-compliant Gift `type`/`port` definitions and typed `decide` holes.
pub fn lift_to_gift_skeleton(
    kind: LiftSourceKind,
    input: &str,
    options: &LiftOptions,
) -> Result<LiftedSkeleton, LiftError> {
    if input.trim().is_empty() {
        return Err(LiftError::EmptyInput);
    }
    if !is_valid_ascii_ident(&options.module_name) {
        return Err(LiftError::InvalidModuleName(options.module_name.clone()));
    }

    let mut warnings = Vec::new();
    let types = match kind {
        LiftSourceKind::RustStruct => parse_rust_structs(input, options, &mut warnings)?,
        LiftSourceKind::SqlDdl => parse_sql_ddl(input, options, &mut warnings)?,
        LiftSourceKind::OpenApiJson => parse_openapi_json(input, options, &mut warnings)?,
        LiftSourceKind::Protobuf => parse_protobuf(input, options, &mut warnings)?,
    };

    if types.is_empty() {
        return Err(LiftError::NoEntitiesFound(kind));
    }

    let (gift_source, decide_hole_count) = emit_adr074_gift_skeleton(kind, options, &types);

    Ok(LiftedSkeleton {
        source_kind: kind,
        module_name: options.module_name.clone(),
        types,
        gift_source,
        decide_hole_count,
        warnings,
    })
}

fn parse_rust_structs(
    input: &str,
    options: &LiftOptions,
    warnings: &mut Vec<String>,
) -> Result<Vec<LiftedType>, LiftError> {
    let cleaned = strip_c_style_comments(input);
    let mut parsed_by_name: BTreeMap<String, LiftedType> = BTreeMap::new();
    let mut cursor = 0usize;

    while let Some(rel_idx) = cleaned[cursor..].find("struct ") {
        let start = cursor + rel_idx + "struct ".len();
        let rest = &cleaned[start..];
        let Some(brace_open_rel) = rest.find('{') else {
            break;
        };
        let header = rest[..brace_open_rel].trim();
        let struct_name = header
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
            .trim();

        let body_start = start + brace_open_rel + 1;
        let Some(brace_close_rel) = find_matching_brace(&cleaned[body_start..]) else {
            return Err(LiftError::ParseFailure {
                kind: LiftSourceKind::RustStruct,
                detail: format!("unterminated struct body for '{struct_name}'"),
            });
        };
        let body = &cleaned[body_start..body_start + brace_close_rel];
        cursor = body_start + brace_close_rel + 1;

        if struct_name.is_empty() {
            continue;
        }

        let mut fields = Vec::new();
        for raw_entry in split_top_level(body, ',') {
            let entry = strip_leading_rust_attrs(raw_entry.trim());
            if entry.is_empty() {
                continue;
            }
            let Some((lhs, rhs)) = entry.split_once(':') else {
                continue;
            };
            let field_name = lhs
                .split_whitespace()
                .last()
                .unwrap_or("")
                .trim_start_matches("r#");
            let legacy_type = rhs.trim();
            if field_name.is_empty() || legacy_type.is_empty() {
                continue;
            }
            let (base_gift_type, is_optional) =
                map_rust_type_to_gift(legacy_type, struct_name, field_name, warnings);
            let is_secret = options.wrap_sensitive_as_secret && is_sensitive_field_name(field_name);
            let gift_type = apply_secret_wrapper(&base_gift_type, is_secret);
            fields.push(LiftedField {
                name: to_snake_case(field_name),
                gift_type,
                legacy_type: legacy_type.to_string(),
                is_secret,
                is_optional,
            });
        }

        let canonical_name = to_pascal_case(struct_name);
        parsed_by_name.insert(
            canonical_name.clone(),
            LiftedType {
                name: canonical_name,
                fields,
            },
        );
    }

    Ok(parsed_by_name.into_values().collect())
}

fn parse_sql_ddl(
    input: &str,
    options: &LiftOptions,
    warnings: &mut Vec<String>,
) -> Result<Vec<LiftedType>, LiftError> {
    let cleaned = strip_sql_comments(input);
    let upper = cleaned.to_ascii_uppercase();
    let mut parsed_by_name: BTreeMap<String, LiftedType> = BTreeMap::new();
    let mut cursor = 0usize;

    while let Some(rel_idx) = upper[cursor..].find("CREATE TABLE") {
        let after_kw = cursor + rel_idx + "CREATE TABLE".len();
        let rest_orig = &cleaned[after_kw..];
        let Some(open_paren_rel) = rest_orig.find('(') else {
            return Err(LiftError::ParseFailure {
                kind: LiftSourceKind::SqlDdl,
                detail: String::from("CREATE TABLE missing column list '('"),
            });
        };
        let raw_table_header = rest_orig[..open_paren_rel].trim();
        let table_token = raw_table_header
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| c == '"' || c == '`' || c == '[' || c == ']');
        let table_short = table_token.rsplit('.').next().unwrap_or(table_token);

        let body_start = after_kw + open_paren_rel + 1;
        let Some(close_paren_rel) = find_matching_paren(&cleaned[body_start..]) else {
            return Err(LiftError::ParseFailure {
                kind: LiftSourceKind::SqlDdl,
                detail: format!("unterminated column list for table '{table_short}'"),
            });
        };
        let body = &cleaned[body_start..body_start + close_paren_rel];
        cursor = body_start + close_paren_rel + 1;

        if table_short.is_empty() {
            continue;
        }
        let type_name = to_pascal_case(table_short);
        let mut fields = Vec::new();

        for raw_col in split_top_level(body, ',') {
            let col = raw_col.trim();
            if col.is_empty() {
                continue;
            }
            let col_upper = col.to_ascii_uppercase();
            if col_upper.starts_with("PRIMARY KEY")
                || col_upper.starts_with("FOREIGN KEY")
                || col_upper.starts_with("CONSTRAINT ")
                || col_upper.starts_with("UNIQUE")
                || col_upper.starts_with("CHECK")
                || col_upper.starts_with("INDEX")
            {
                continue;
            }
            let mut parts = col.split_whitespace();
            let Some(raw_name) = parts.next() else {
                continue;
            };
            let Some(raw_type) = parts.next() else {
                continue;
            };
            let col_name =
                raw_name.trim_matches(|c: char| c == '"' || c == '`' || c == '[' || c == ']');
            let is_not_null = col_upper.contains("NOT NULL") || col_upper.contains("PRIMARY KEY");
            let is_optional = !is_not_null;
            let base_type = map_sql_type_to_gift(raw_type, &type_name, col_name, warnings);
            let with_opt = if is_optional {
                format!("Option<{base_type}>")
            } else {
                base_type
            };
            let is_secret = options.wrap_sensitive_as_secret && is_sensitive_field_name(col_name);
            let gift_type = apply_secret_wrapper(&with_opt, is_secret);
            fields.push(LiftedField {
                name: to_snake_case(col_name),
                gift_type,
                legacy_type: raw_type.to_string(),
                is_secret,
                is_optional,
            });
        }

        parsed_by_name.insert(
            type_name.clone(),
            LiftedType {
                name: type_name,
                fields,
            },
        );
    }

    Ok(parsed_by_name.into_values().collect())
}

fn parse_openapi_json(
    input: &str,
    options: &LiftOptions,
    warnings: &mut Vec<String>,
) -> Result<Vec<LiftedType>, LiftError> {
    let root: Value = serde_json::from_str(input).map_err(|err| LiftError::ParseFailure {
        kind: LiftSourceKind::OpenApiJson,
        detail: err.to_string(),
    })?;

    let mut schemas_map: BTreeMap<String, &Value> = BTreeMap::new();
    if let Some(schemas) = root
        .get("components")
        .and_then(|c| c.get("schemas"))
        .and_then(Value::as_object)
    {
        for (name, schema) in schemas {
            schemas_map.insert(name.clone(), schema);
        }
    } else if root.get("properties").and_then(Value::as_object).is_some() {
        let title = root
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("RootPayload");
        schemas_map.insert(title.to_string(), &root);
    }

    let mut result = Vec::new();
    for (schema_name, schema_val) in schemas_map {
        let Some(props) = schema_val.get("properties").and_then(Value::as_object) else {
            continue;
        };
        let mut required_set: BTreeSet<String> = BTreeSet::new();
        if let Some(req_arr) = schema_val.get("required").and_then(Value::as_array) {
            for item in req_arr {
                if let Some(s) = item.as_str() {
                    required_set.insert(s.to_string());
                }
            }
        }

        let canonical_name = to_pascal_case(&schema_name);
        let mut fields = Vec::new();
        for (prop_name, prop_schema) in props {
            let (legacy_desc, base_gift) =
                map_openapi_schema_to_gift(prop_schema, &canonical_name, prop_name, warnings);
            let is_optional = !required_set.contains(prop_name);
            let with_opt = if is_optional {
                format!("Option<{base_gift}>")
            } else {
                base_gift
            };
            let is_secret = options.wrap_sensitive_as_secret && is_sensitive_field_name(prop_name);
            let gift_type = apply_secret_wrapper(&with_opt, is_secret);
            fields.push(LiftedField {
                name: to_snake_case(prop_name),
                gift_type,
                legacy_type: legacy_desc,
                is_secret,
                is_optional,
            });
        }

        result.push(LiftedType {
            name: canonical_name,
            fields,
        });
    }

    Ok(result)
}

fn parse_protobuf(
    input: &str,
    options: &LiftOptions,
    warnings: &mut Vec<String>,
) -> Result<Vec<LiftedType>, LiftError> {
    let cleaned = strip_c_style_comments(input);
    let mut parsed_by_name: BTreeMap<String, LiftedType> = BTreeMap::new();
    let mut cursor = 0usize;

    while let Some(rel_idx) = cleaned[cursor..].find("message ") {
        let start = cursor + rel_idx + "message ".len();
        let rest = &cleaned[start..];
        let Some(open_brace_rel) = rest.find('{') else {
            break;
        };
        let msg_name = rest[..open_brace_rel].trim();
        let body_start = start + open_brace_rel + 1;
        let Some(close_brace_rel) = find_matching_brace(&cleaned[body_start..]) else {
            return Err(LiftError::ParseFailure {
                kind: LiftSourceKind::Protobuf,
                detail: format!("unterminated message body for '{msg_name}'"),
            });
        };
        let body = &cleaned[body_start..body_start + close_brace_rel];
        cursor = body_start + close_brace_rel + 1;

        if msg_name.is_empty() {
            continue;
        }
        let canonical_name = to_pascal_case(msg_name);
        let mut fields = Vec::new();

        for raw_stmt in body.split(';') {
            let stmt = raw_stmt.trim();
            if stmt.is_empty()
                || stmt.starts_with("reserved ")
                || stmt.starts_with("option ")
                || stmt.starts_with("oneof ")
            {
                continue;
            }
            let Some((lhs, _tag)) = stmt.split_once('=') else {
                continue;
            };
            let tokens: Vec<&str> = lhs.split_whitespace().collect();
            let (modifier, proto_ty, field_name) = match tokens.as_slice() {
                [ty, name] => (None, *ty, *name),
                [qual, ty, name] => (Some(*qual), *ty, *name),
                _ => continue,
            };
            let is_optional = matches!(modifier, Some("optional"));
            let is_repeated = matches!(modifier, Some("repeated"));
            let base = map_proto_type_to_gift(proto_ty, &canonical_name, field_name, warnings);
            let wrapped = if is_repeated {
                format!("List<{base}>")
            } else if is_optional {
                format!("Option<{base}>")
            } else {
                base
            };
            let is_secret = options.wrap_sensitive_as_secret && is_sensitive_field_name(field_name);
            let gift_type = apply_secret_wrapper(&wrapped, is_secret);
            let legacy_type = match modifier {
                Some(m) => format!("{m} {proto_ty}"),
                None => proto_ty.to_string(),
            };
            fields.push(LiftedField {
                name: to_snake_case(field_name),
                gift_type,
                legacy_type,
                is_secret,
                is_optional,
            });
        }

        parsed_by_name.insert(
            canonical_name.clone(),
            LiftedType {
                name: canonical_name,
                fields,
            },
        );
    }

    Ok(parsed_by_name.into_values().collect())
}

fn emit_adr074_gift_skeleton(
    kind: LiftSourceKind,
    options: &LiftOptions,
    types: &[LiftedType],
) -> (String, usize) {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated by `giftc lift` (ADR-074 compliant, zero at-attributes, +0 keywords)"
    );
    let _ = writeln!(out, "// Source format: {kind}");
    let _ = writeln!(out, "// Module: {}", options.module_name);
    out.push('\n');

    let mut decide_holes = 0usize;

    for ty in types {
        let _ = writeln!(out, "type {} = {{", ty.name);
        for field in &ty.fields {
            let _ = writeln!(out, "  {}: {},", field.name, field.gift_type);
        }
        out.push_str("}\n\n");

        let snake = to_snake_case(&ty.name);
        if options.emit_port_contract {
            let _ = writeln!(out, "port Legacy{}Port {{", ty.name);
            let _ = writeln!(out, "  fn import_{snake}(raw: {}) -> {}", ty.name, ty.name);
            out.push_str("}\n\n");
        }

        let _ = writeln!(out, "fn lift_{snake}(input: {}) -> {} {{", ty.name, ty.name);
        let _ = writeln!(
            out,
            "  decide(\"Verify invariants and transition logic for {}\")",
            ty.name
        );
        out.push_str("}\n\n");
        decide_holes += 1;
    }

    (out, decide_holes)
}

fn map_rust_type_to_gift(
    raw: &str,
    type_name: &str,
    field_name: &str,
    warnings: &mut Vec<String>,
) -> (String, bool) {
    let trimmed = raw.trim();
    if let Some(inner) = strip_generic_wrapper(trimmed, "Option") {
        let (mapped, _) = map_rust_type_to_gift(inner, type_name, field_name, warnings);
        return (format!("Option<{mapped}>"), true);
    }
    if let Some(inner) = strip_generic_wrapper(trimmed, "Vec") {
        let (mapped, _) = map_rust_type_to_gift(inner, type_name, field_name, warnings);
        return (format!("List<{mapped}>"), false);
    }
    let mapped = match trimmed {
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" => String::from("Int"),
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => String::from("Nat"),
        "bool" => String::from("Bool"),
        "String" | "&str" | "&'static str" => String::from("Text"),
        "f32" | "f64" => {
            warnings.push(format!(
                "W-LIFT-FLOAT-TO-DECIMAL: {type_name}.{field_name} lifted from {trimmed} to exact Decimal"
            ));
            String::from("Decimal")
        }
        other => to_pascal_case(other),
    };
    (mapped, false)
}

fn map_sql_type_to_gift(
    raw: &str,
    table_name: &str,
    col_name: &str,
    warnings: &mut Vec<String>,
) -> String {
    let base_upper = raw
        .split('(')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_ascii_uppercase();
    match base_upper.as_str() {
        "INT" | "INTEGER" | "BIGINT" | "SMALLINT" | "TINYINT" | "INT4" | "INT8" => {
            String::from("Int")
        }
        "SERIAL" | "BIGSERIAL" | "SMALLSERIAL" => String::from("Nat"),
        "BOOL" | "BOOLEAN" => String::from("Bool"),
        "TEXT" | "VARCHAR" | "CHAR" | "CHARACTER" | "NVARCHAR" | "UUID" | "JSON" | "JSONB" => {
            String::from("Text")
        }
        "DECIMAL" | "NUMERIC" | "MONEY" => String::from("Decimal"),
        "FLOAT" | "DOUBLE" | "REAL" | "FLOAT4" | "FLOAT8" => {
            warnings.push(format!(
                "W-LIFT-FLOAT-TO-DECIMAL: {table_name}.{col_name} lifted from {raw} to exact Decimal"
            ));
            String::from("Decimal")
        }
        "TIMESTAMP" | "TIMESTAMPTZ" | "DATE" | "DATETIME" => String::from("Timestamp"),
        "BYTEA" | "BLOB" | "BINARY" | "VARBINARY" => String::from("Bytes"),
        _ => String::from("Text"),
    }
}

fn map_openapi_schema_to_gift(
    schema: &Value,
    type_name: &str,
    prop_name: &str,
    warnings: &mut Vec<String>,
) -> (String, String) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let target = reference.rsplit('/').next().unwrap_or("Unknown");
        return (reference.to_string(), to_pascal_case(target));
    }
    let ty = schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("string");
    let format = schema.get("format").and_then(Value::as_str).unwrap_or("");
    match ty {
        "integer" => (String::from("integer"), String::from("Int")),
        "number" => {
            warnings.push(format!(
                "W-LIFT-FLOAT-TO-DECIMAL: {type_name}.{prop_name} lifted from OpenAPI number to exact Decimal"
            ));
            (String::from("number"), String::from("Decimal"))
        }
        "boolean" => (String::from("boolean"), String::from("Bool")),
        "array" => {
            let item_val = schema.get("items").unwrap_or(&Value::Null);
            let (inner_legacy, inner_gift) =
                map_openapi_schema_to_gift(item_val, type_name, prop_name, warnings);
            (
                format!("array<{inner_legacy}>"),
                format!("List<{inner_gift}>"),
            )
        }
        "string" if format == "date-time" || format == "date" => {
            (format!("string({format})"), String::from("Timestamp"))
        }
        "string" if format == "byte" || format == "binary" => {
            (format!("string({format})"), String::from("Bytes"))
        }
        _ => (ty.to_string(), String::from("Text")),
    }
}

fn map_proto_type_to_gift(
    proto_ty: &str,
    msg_name: &str,
    field_name: &str,
    warnings: &mut Vec<String>,
) -> String {
    match proto_ty {
        "int32" | "int64" | "sint32" | "sint64" | "sfixed32" | "sfixed64" => String::from("Int"),
        "uint32" | "uint64" | "fixed32" | "fixed64" => String::from("Nat"),
        "bool" => String::from("Bool"),
        "string" => String::from("Text"),
        "bytes" => String::from("Bytes"),
        "float" | "double" => {
            warnings.push(format!(
                "W-LIFT-FLOAT-TO-DECIMAL: {msg_name}.{field_name} lifted from proto {proto_ty} to exact Decimal"
            ));
            String::from("Decimal")
        }
        other => to_pascal_case(other),
    }
}

fn apply_secret_wrapper(ty: &str, is_secret: bool) -> String {
    if is_secret {
        format!("Secret<{ty}>")
    } else {
        ty.to_string()
    }
}

fn is_sensitive_field_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let sensitive_tokens = [
        "password",
        "passwd",
        "secret",
        "token",
        "ssn",
        "tax_id",
        "credit_card",
        "card_number",
        "cvv",
        "api_key",
        "private_key",
        "email",
        "phone",
        "dob",
        "birth_date",
        "iban",
        "routing_number",
    ];
    for token in sensitive_tokens {
        if lower == token || lower.contains(token) {
            return true;
        }
    }
    false
}

// ============================================================================
// #36 Production Shadow-Diff Structural Comparator
// ============================================================================

/// Single canonical `GFTREC01` execution record from either a legacy or Gift stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowRecord {
    /// Must equal `GFTREC01_MAGIC` (`"GFTREC01"`).
    pub magic: String,
    /// Logical partition or correlation stream identifier.
    pub stream_id: String,
    /// Monotonic sequence number within `stream_id`.
    pub sequence: u64,
    /// Operation or transition name.
    pub operation: String,
    /// Deterministic key-value output payload.
    pub payload: BTreeMap<String, String>,
    /// Explicit per-record `Secret`/PII field names to redact before hashing/diffing.
    pub secret_fields: BTreeSet<String>,
}

/// Classification of a structural divergence between legacy and Gift shadow streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DivergenceKind {
    InvalidMagic {
        side: String,
        expected: String,
        actual: String,
    },
    MissingInGift,
    UnexpectedInGift,
    OperationMismatch {
        legacy: String,
        gift: String,
    },
    MissingField {
        field: String,
    },
    ExtraField {
        field: String,
    },
    FieldValueMismatch {
        field: String,
        legacy_value: String,
        gift_value: String,
    },
}

/// Single structural divergence anchored to `(stream_id, sequence)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowDivergence {
    pub stream_id: String,
    pub sequence: u64,
    pub kind: DivergenceKind,
}

/// Cryptographic cutover certificate issued **only** when zero structural divergence
/// is observed over non-empty `GFTREC01` streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutoverCertificate {
    pub certificate_id: String,
    pub stream_magic: String,
    pub verified_record_count: usize,
    pub redacted_field_count: usize,
    pub legacy_stream_sha256: String,
    pub gift_stream_sha256: String,
    pub certificate_sha256: String,
}

/// Full structural comparison report produced by `compare_shadow_streams`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowDiffReport {
    pub total_legacy_records: usize,
    pub total_gift_records: usize,
    pub matched_records: usize,
    pub redacted_field_count: usize,
    pub divergences: Vec<ShadowDivergence>,
    pub certificate: Option<CutoverCertificate>,
}

impl ShadowDiffReport {
    /// Returns `true` iff a valid `CutoverCertificate` was issued (zero divergences).
    pub fn is_cutover_ready(&self) -> bool {
        self.certificate.is_some() && self.divergences.is_empty()
    }
}

/// Structurally compares paired legacy and Gift `GFTREC01` shadow streams with automatic
/// `Secret`/PII field redaction. Issues a `CutoverCertificate` **only** on zero divergence
/// across at least one verified record.
pub fn compare_shadow_streams(
    legacy_stream: &[ShadowRecord],
    gift_stream: &[ShadowRecord],
    global_redacted_fields: &BTreeSet<String>,
) -> ShadowDiffReport {
    let mut legacy_index: BTreeMap<(String, u64), &ShadowRecord> = BTreeMap::new();
    let mut gift_index: BTreeMap<(String, u64), &ShadowRecord> = BTreeMap::new();
    let mut all_keys: BTreeSet<(String, u64)> = BTreeSet::new();

    for rec in legacy_stream {
        let key = (rec.stream_id.clone(), rec.sequence);
        all_keys.insert(key.clone());
        legacy_index.insert(key, rec);
    }
    for rec in gift_stream {
        let key = (rec.stream_id.clone(), rec.sequence);
        all_keys.insert(key.clone());
        gift_index.insert(key, rec);
    }

    let mut divergences = Vec::new();
    let mut matched_records = 0usize;
    let mut redacted_field_count = 0usize;
    let mut legacy_hasher = Sha256::new();
    let mut gift_hasher = Sha256::new();

    for key in &all_keys {
        let (stream_id, sequence) = key;
        match (legacy_index.get(key), gift_index.get(key)) {
            (Some(leg), None) => {
                divergences.push(ShadowDivergence {
                    stream_id: stream_id.clone(),
                    sequence: *sequence,
                    kind: DivergenceKind::MissingInGift,
                });
                hash_redacted_record(&mut legacy_hasher, leg, global_redacted_fields);
            }
            (None, Some(gif)) => {
                divergences.push(ShadowDivergence {
                    stream_id: stream_id.clone(),
                    sequence: *sequence,
                    kind: DivergenceKind::UnexpectedInGift,
                });
                hash_redacted_record(&mut gift_hasher, gif, global_redacted_fields);
            }
            (Some(leg), Some(gif)) => {
                let mut record_ok = true;
                if leg.magic != GFTREC01_MAGIC {
                    record_ok = false;
                    divergences.push(ShadowDivergence {
                        stream_id: stream_id.clone(),
                        sequence: *sequence,
                        kind: DivergenceKind::InvalidMagic {
                            side: String::from("legacy"),
                            expected: GFTREC01_MAGIC.to_string(),
                            actual: leg.magic.clone(),
                        },
                    });
                }
                if gif.magic != GFTREC01_MAGIC {
                    record_ok = false;
                    divergences.push(ShadowDivergence {
                        stream_id: stream_id.clone(),
                        sequence: *sequence,
                        kind: DivergenceKind::InvalidMagic {
                            side: String::from("gift"),
                            expected: GFTREC01_MAGIC.to_string(),
                            actual: gif.magic.clone(),
                        },
                    });
                }
                if leg.operation != gif.operation {
                    record_ok = false;
                    divergences.push(ShadowDivergence {
                        stream_id: stream_id.clone(),
                        sequence: *sequence,
                        kind: DivergenceKind::OperationMismatch {
                            legacy: leg.operation.clone(),
                            gift: gif.operation.clone(),
                        },
                    });
                }

                let mut field_names: BTreeSet<&String> = BTreeSet::new();
                for k in leg.payload.keys() {
                    field_names.insert(k);
                }
                for k in gif.payload.keys() {
                    field_names.insert(k);
                }

                for field in field_names {
                    let should_redact = global_redacted_fields.contains(field)
                        || leg.secret_fields.contains(field)
                        || gif.secret_fields.contains(field)
                        || is_sensitive_field_name(field);

                    match (leg.payload.get(field), gif.payload.get(field)) {
                        (Some(_), None) => {
                            record_ok = false;
                            divergences.push(ShadowDivergence {
                                stream_id: stream_id.clone(),
                                sequence: *sequence,
                                kind: DivergenceKind::MissingField {
                                    field: field.clone(),
                                },
                            });
                        }
                        (None, Some(_)) => {
                            record_ok = false;
                            divergences.push(ShadowDivergence {
                                stream_id: stream_id.clone(),
                                sequence: *sequence,
                                kind: DivergenceKind::ExtraField {
                                    field: field.clone(),
                                },
                            });
                        }
                        (Some(lv), Some(gv)) => {
                            let (cmp_l, cmp_g) = if should_redact {
                                redacted_field_count += 1;
                                (redact_field_value(field, lv), redact_field_value(field, gv))
                            } else {
                                (lv.clone(), gv.clone())
                            };
                            if cmp_l != cmp_g {
                                record_ok = false;
                                divergences.push(ShadowDivergence {
                                    stream_id: stream_id.clone(),
                                    sequence: *sequence,
                                    kind: DivergenceKind::FieldValueMismatch {
                                        field: field.clone(),
                                        legacy_value: cmp_l,
                                        gift_value: cmp_g,
                                    },
                                });
                            }
                        }
                        (None, None) => {}
                    }
                }

                hash_redacted_record(&mut legacy_hasher, leg, global_redacted_fields);
                hash_redacted_record(&mut gift_hasher, gif, global_redacted_fields);

                if record_ok {
                    matched_records += 1;
                }
            }
            (None, None) => {}
        }
    }

    let legacy_stream_sha256 = hex_encode(&legacy_hasher.finalize());
    let gift_stream_sha256 = hex_encode(&gift_hasher.finalize());

    let certificate = if divergences.is_empty() && matched_records > 0 {
        let mut cert_hasher = Sha256::new();
        cert_hasher.update(b"GIFT-CUTOVER-CERT-V1|");
        cert_hasher.update(GFTREC01_MAGIC.as_bytes());
        cert_hasher.update(b"|");
        cert_hasher.update(matched_records.to_string().as_bytes());
        cert_hasher.update(b"|");
        cert_hasher.update(redacted_field_count.to_string().as_bytes());
        cert_hasher.update(b"|");
        cert_hasher.update(legacy_stream_sha256.as_bytes());
        cert_hasher.update(b"|");
        cert_hasher.update(gift_stream_sha256.as_bytes());
        let certificate_sha256 = hex_encode(&cert_hasher.finalize());
        let certificate_id = format!("GFTCUT-{}", &certificate_sha256[..16]);

        Some(CutoverCertificate {
            certificate_id,
            stream_magic: GFTREC01_MAGIC.to_string(),
            verified_record_count: matched_records,
            redacted_field_count,
            legacy_stream_sha256,
            gift_stream_sha256,
            certificate_sha256,
        })
    } else {
        None
    };

    ShadowDiffReport {
        total_legacy_records: legacy_stream.len(),
        total_gift_records: gift_stream.len(),
        matched_records,
        redacted_field_count,
        divergences,
        certificate,
    }
}

fn redact_field_value(field: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"GFTREC01-SECRET-FIELD-V1|");
    hasher.update(field.as_bytes());
    hasher.update(b"|");
    hasher.update(value.as_bytes());
    let digest = hex_encode(&hasher.finalize());
    format!("{REDACTED_PREFIX}{}>", &digest[..16])
}

fn hash_redacted_record(
    hasher: &mut Sha256,
    rec: &ShadowRecord,
    global_redacted: &BTreeSet<String>,
) {
    hasher.update(rec.magic.as_bytes());
    hasher.update(b"|");
    hasher.update(rec.stream_id.as_bytes());
    hasher.update(b"|");
    hasher.update(rec.sequence.to_le_bytes());
    hasher.update(b"|");
    hasher.update(rec.operation.as_bytes());
    hasher.update(b"|");
    for (k, v) in &rec.payload {
        hasher.update(k.as_bytes());
        hasher.update(b"=");
        let should_redact = global_redacted.contains(k)
            || rec.secret_fields.contains(k)
            || is_sensitive_field_name(k);
        if should_redact {
            hasher.update(redact_field_value(k, v).as_bytes());
        } else {
            hasher.update(v.as_bytes());
        }
        hasher.update(b";");
    }
    hasher.update(b"\n");
}

// ============================================================================
// #37 C Header (`.h`) & Versioned WIT Monotonic ABI Evolution Gate
// ============================================================================

/// Semantic version for a Gift ABI export surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbiVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl fmt::Display for AbiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Canonical ABI-safe value types shared across C11 headers and Wasm WIT interfaces.
/// Deliberately excludes floating-point types (`f32`/`f64`) to preserve Gift determinism.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbiType {
    Bool,
    I32,
    I64,
    U32,
    U64,
    BytesPtrLen,
    Utf8PtrLen,
    RecordRef(String),
    EnumRef(String),
}

/// Named typed field inside an ABI record or function parameter list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiField {
    pub name: String,
    pub ty: AbiType,
}

/// ABI record (C `struct` / WIT `record`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiRecord {
    pub name: String,
    pub fields: Vec<AbiField>,
}

/// Tagged variant inside an ABI enum (C `enum` / WIT `variant`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiVariant {
    pub name: String,
    pub tag: u32,
    pub payload: Option<AbiType>,
}

/// ABI tagged union / enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiEnum {
    pub name: String,
    pub variants: Vec<AbiVariant>,
}

/// Exported cross-language function signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiFunction {
    pub name: String,
    pub params: Vec<AbiField>,
    pub return_ty: Option<AbiType>,
}

/// Single-source-of-truth ABI schema driving C header, WIT, and zero-unwind shim emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiExportSchema {
    pub namespace: String,
    pub package: String,
    pub version: AbiVersion,
    pub records: BTreeMap<String, AbiRecord>,
    pub enums: BTreeMap<String, AbiEnum>,
    pub functions: BTreeMap<String, AbiFunction>,
}

/// Generated C11 header and versioned Wasm Component Model WIT artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedAbiArtifacts {
    pub c_header: String,
    pub wit_interface: String,
    pub schema_sha256: String,
}

/// Structured breaking-change diagnostic emitted by `verify_monotonic_abi_evolution`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiBreakingViolation {
    pub code: String,
    pub item_path: String,
    pub reason: String,
}

impl fmt::Display for AbiBreakingViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: [{}] {}", self.code, self.item_path, self.reason)
    }
}

/// Deterministically emits both a C11 `.h` header and a versioned Wasm Component Model
/// `.wit` interface from a single `AbiExportSchema`.
pub fn emit_c_header_and_wit(schema: &AbiExportSchema) -> EmittedAbiArtifacts {
    let c_header = render_c_header(schema);
    let wit_interface = render_wit_interface(schema);

    let mut hasher = Sha256::new();
    hasher.update(b"GIFT-ABI-SCHEMA-V1|");
    hasher.update(c_header.as_bytes());
    hasher.update(b"|");
    hasher.update(wit_interface.as_bytes());
    let schema_sha256 = hex_encode(&hasher.finalize());

    EmittedAbiArtifacts {
        c_header,
        wit_interface,
        schema_sha256,
    }
}

/// Enforces strictly additive-only monotonic ABI evolution between `previous` and `candidate`.
/// Returns `Err(violations)` tagged with `E-ABI-BREAKING-CHANGE` on any incompatible change.
pub fn verify_monotonic_abi_evolution(
    previous: &AbiExportSchema,
    candidate: &AbiExportSchema,
) -> Result<(), Vec<AbiBreakingViolation>> {
    let mut violations = Vec::new();

    if previous.namespace != candidate.namespace || previous.package != candidate.package {
        violations.push(AbiBreakingViolation {
            code: ERR_ABI_BREAKING_CHANGE.to_string(),
            item_path: format!("{}:{}", previous.namespace, previous.package),
            reason: format!(
                "package identity changed from '{}:{}' to '{}:{}'",
                previous.namespace, previous.package, candidate.namespace, candidate.package
            ),
        });
    }

    if candidate.version.major != previous.version.major {
        violations.push(AbiBreakingViolation {
            code: ERR_ABI_BREAKING_CHANGE.to_string(),
            item_path: String::from("version.major"),
            reason: format!(
                "major version changed from {} to {}; monotonic evolution requires fixed major",
                previous.version.major, candidate.version.major
            ),
        });
    } else if candidate.version < previous.version {
        violations.push(AbiBreakingViolation {
            code: ERR_ABI_BREAKING_CHANGE.to_string(),
            item_path: String::from("version"),
            reason: format!(
                "version regressed from {} to {}",
                previous.version, candidate.version
            ),
        });
    }

    // 1. Records: every prior record must remain; existing fields must match in exact order & type.
    for (rec_name, prev_rec) in &previous.records {
        match candidate.records.get(rec_name) {
            None => {
                violations.push(AbiBreakingViolation {
                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                    item_path: format!("record.{rec_name}"),
                    reason: String::from("record was removed"),
                });
            }
            Some(cand_rec) => {
                if cand_rec.fields.len() < prev_rec.fields.len() {
                    violations.push(AbiBreakingViolation {
                        code: ERR_ABI_BREAKING_CHANGE.to_string(),
                        item_path: format!("record.{rec_name}"),
                        reason: format!(
                            "field count shrunk from {} to {}",
                            prev_rec.fields.len(),
                            cand_rec.fields.len()
                        ),
                    });
                }
                for (idx, prev_field) in prev_rec.fields.iter().enumerate() {
                    match cand_rec.fields.get(idx) {
                        None => {
                            violations.push(AbiBreakingViolation {
                                code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                item_path: format!("record.{rec_name}.{}", prev_field.name),
                                reason: format!("field at index {idx} was removed"),
                            });
                        }
                        Some(cand_field) => {
                            if cand_field.name != prev_field.name {
                                violations.push(AbiBreakingViolation {
                                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                    item_path: format!("record.{rec_name}[{idx}]"),
                                    reason: format!(
                                        "field at index {idx} renamed/reordered from '{}' to '{}'",
                                        prev_field.name, cand_field.name
                                    ),
                                });
                            }
                            if cand_field.ty != prev_field.ty {
                                violations.push(AbiBreakingViolation {
                                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                    item_path: format!("record.{rec_name}.{}", prev_field.name),
                                    reason: format!(
                                        "field type changed from {:?} to {:?}",
                                        prev_field.ty, cand_field.ty
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Enums: every prior enum and variant must remain with identical tag & payload.
    for (enum_name, prev_enum) in &previous.enums {
        match candidate.enums.get(enum_name) {
            None => {
                violations.push(AbiBreakingViolation {
                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                    item_path: format!("enum.{enum_name}"),
                    reason: String::from("enum was removed"),
                });
            }
            Some(cand_enum) => {
                let mut cand_by_name: BTreeMap<&str, &AbiVariant> = BTreeMap::new();
                let mut cand_tags: BTreeSet<u32> = BTreeSet::new();
                for v in &cand_enum.variants {
                    if !cand_tags.insert(v.tag) {
                        violations.push(AbiBreakingViolation {
                            code: ERR_ABI_BREAKING_CHANGE.to_string(),
                            item_path: format!("enum.{enum_name}.{}", v.name),
                            reason: format!("duplicate discriminant tag {}", v.tag),
                        });
                    }
                    cand_by_name.insert(v.name.as_str(), v);
                }

                for prev_var in &prev_enum.variants {
                    match cand_by_name.get(prev_var.name.as_str()) {
                        None => {
                            violations.push(AbiBreakingViolation {
                                code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                item_path: format!("enum.{enum_name}.{}", prev_var.name),
                                reason: String::from("variant was removed"),
                            });
                        }
                        Some(cand_var) => {
                            if cand_var.tag != prev_var.tag {
                                violations.push(AbiBreakingViolation {
                                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                    item_path: format!("enum.{enum_name}.{}", prev_var.name),
                                    reason: format!(
                                        "variant discriminant tag changed from {} to {}",
                                        prev_var.tag, cand_var.tag
                                    ),
                                });
                            }
                            if cand_var.payload != prev_var.payload {
                                violations.push(AbiBreakingViolation {
                                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                                    item_path: format!("enum.{enum_name}.{}", prev_var.name),
                                    reason: format!(
                                        "variant payload changed from {:?} to {:?}",
                                        prev_var.payload, cand_var.payload
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Functions: every prior export must remain with identical params and return type.
    for (fn_name, prev_fn) in &previous.functions {
        match candidate.functions.get(fn_name) {
            None => {
                violations.push(AbiBreakingViolation {
                    code: ERR_ABI_BREAKING_CHANGE.to_string(),
                    item_path: format!("fn.{fn_name}"),
                    reason: String::from("exported function was removed"),
                });
            }
            Some(cand_fn) => {
                if cand_fn.params != prev_fn.params {
                    violations.push(AbiBreakingViolation {
                        code: ERR_ABI_BREAKING_CHANGE.to_string(),
                        item_path: format!("fn.{fn_name}.params"),
                        reason: String::from("function parameter list changed"),
                    });
                }
                if cand_fn.return_ty != prev_fn.return_ty {
                    violations.push(AbiBreakingViolation {
                        code: ERR_ABI_BREAKING_CHANGE.to_string(),
                        item_path: format!("fn.{fn_name}.return"),
                        reason: format!(
                            "return type changed from {:?} to {:?}",
                            prev_fn.return_ty, cand_fn.return_ty
                        ),
                    });
                }
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

fn render_c_header(schema: &AbiExportSchema) -> String {
    let pkg_snake = to_snake_case(&schema.package);
    let guard = format!(
        "GIFT_ABI_{}_{}_H",
        to_snake_case(&schema.namespace).to_ascii_uppercase(),
        pkg_snake.to_ascii_uppercase()
    );
    let mut out = String::new();
    let _ = writeln!(
        out,
        "/* Generated by Gift Monotonic ABI Gate — DO NOT EDIT */"
    );
    let _ = writeln!(
        out,
        "/* Package: {}:{}@{} */",
        schema.namespace, schema.package, schema.version
    );
    let _ = writeln!(out, "#ifndef {guard}");
    let _ = writeln!(out, "#define {guard}\n");
    out.push_str("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n\n");
    out.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n");

    let _ = writeln!(
        out,
        "#define GIFT_ABI_VERSION_MAJOR {}u",
        schema.version.major
    );
    let _ = writeln!(
        out,
        "#define GIFT_ABI_VERSION_MINOR {}u",
        schema.version.minor
    );
    let _ = writeln!(
        out,
        "#define GIFT_ABI_VERSION_PATCH {}u\n",
        schema.version.patch
    );

    out.push_str("typedef enum {\n");
    out.push_str("  GIFT_FFI_OK = 0,\n");
    out.push_str("  GIFT_FFI_PANIC_CONTAINED = 1,\n");
    out.push_str("  GIFT_FFI_INVALID_ARGUMENT = 2,\n");
    out.push_str("  GIFT_FFI_NULL_POINTER = 3,\n");
    out.push_str("  GIFT_FFI_BUFFER_TOO_SMALL = 4,\n");
    out.push_str("  GIFT_FFI_ABI_VERSION_MISMATCH = 5,\n");
    out.push_str("  GIFT_FFI_INTERNAL_FAULT = 6\n");
    out.push_str("} gift_ffi_error_code_t;\n\n");

    out.push_str(
        "typedef struct {\n  const uint8_t* ptr;\n  size_t len;\n} gift_bytes_view_t;\n\n",
    );

    for (enum_name, abi_enum) in &schema.enums {
        let c_name = format!("gift_{pkg_snake}_{}_t", to_snake_case(enum_name));
        let prefix = format!(
            "GIFT_{}_{}",
            pkg_snake.to_ascii_uppercase(),
            to_snake_case(enum_name).to_ascii_uppercase()
        );
        out.push_str("typedef enum {\n");
        for (idx, var) in abi_enum.variants.iter().enumerate() {
            let comma = if idx + 1 == abi_enum.variants.len() {
                ""
            } else {
                ","
            };
            let _ = writeln!(
                out,
                "  {prefix}_{} = {}{comma}",
                to_snake_case(&var.name).to_ascii_uppercase(),
                var.tag
            );
        }
        let _ = writeln!(out, "}} {c_name};\n");
    }

    for (rec_name, rec) in &schema.records {
        let c_name = format!("gift_{pkg_snake}_{}_t", to_snake_case(rec_name));
        out.push_str("typedef struct {\n");
        for field in &rec.fields {
            let c_ty = abi_type_to_c(&field.ty, &pkg_snake);
            let _ = writeln!(out, "  {c_ty} {};", to_snake_case(&field.name));
        }
        let _ = writeln!(out, "}} {c_name};\n");
    }

    for (fn_name, func) in &schema.functions {
        let symbol = format!("gift_{pkg_snake}_{}", to_snake_case(fn_name));
        let mut params = Vec::new();
        for p in &func.params {
            params.push(format!(
                "{} {}",
                abi_type_to_c(&p.ty, &pkg_snake),
                to_snake_case(&p.name)
            ));
        }
        if let Some(ret) = &func.return_ty {
            params.push(format!("{}* out_result", abi_type_to_c(ret, &pkg_snake)));
        }
        let param_list = if params.is_empty() {
            String::from("void")
        } else {
            params.join(", ")
        };
        let _ = writeln!(out, "int32_t {symbol}({param_list});");
    }

    out.push_str("\n#ifdef __cplusplus\n}\n#endif\n\n");
    let _ = writeln!(out, "#endif /* {guard} */");
    out
}

fn render_wit_interface(schema: &AbiExportSchema) -> String {
    let ns_kebab = to_kebab_case(&schema.namespace);
    let pkg_kebab = to_kebab_case(&schema.package);
    let mut out = String::new();
    let _ = writeln!(out, "package {ns_kebab}:{pkg_kebab}@{};", schema.version);
    out.push('\n');
    let _ = writeln!(out, "interface {pkg_kebab}-api {{");

    for (enum_name, abi_enum) in &schema.enums {
        let wit_name = to_kebab_case(enum_name);
        let _ = writeln!(out, "  variant {wit_name} {{");
        for var in &abi_enum.variants {
            let var_kebab = to_kebab_case(&var.name);
            match &var.payload {
                Some(ty) => {
                    let _ = writeln!(out, "    {var_kebab}({}),", abi_type_to_wit(ty));
                }
                None => {
                    let _ = writeln!(out, "    {var_kebab},");
                }
            }
        }
        out.push_str("  }\n");
    }

    for (rec_name, rec) in &schema.records {
        let wit_name = to_kebab_case(rec_name);
        let _ = writeln!(out, "  record {wit_name} {{");
        for field in &rec.fields {
            let _ = writeln!(
                out,
                "    {}: {},",
                to_kebab_case(&field.name),
                abi_type_to_wit(&field.ty)
            );
        }
        out.push_str("  }\n");
    }

    for (fn_name, func) in &schema.functions {
        let wit_fn = to_kebab_case(fn_name);
        let params: Vec<String> = func
            .params
            .iter()
            .map(|p| format!("{}: {}", to_kebab_case(&p.name), abi_type_to_wit(&p.ty)))
            .collect();
        let ret_clause = match &func.return_ty {
            Some(ret) => format!("result<{}, s32>", abi_type_to_wit(ret)),
            None => String::from("result<_, s32>"),
        };
        let _ = writeln!(
            out,
            "  {wit_fn}: func({}) -> {ret_clause};",
            params.join(", ")
        );
    }

    out.push_str("}\n\n");
    let _ = writeln!(out, "world {pkg_kebab}-world {{");
    let _ = writeln!(out, "  export {pkg_kebab}-api;");
    out.push_str("}\n");
    out
}

fn abi_type_to_c(ty: &AbiType, pkg_snake: &str) -> String {
    match ty {
        AbiType::Bool => String::from("bool"),
        AbiType::I32 => String::from("int32_t"),
        AbiType::I64 => String::from("int64_t"),
        AbiType::U32 => String::from("uint32_t"),
        AbiType::U64 => String::from("uint64_t"),
        AbiType::BytesPtrLen | AbiType::Utf8PtrLen => String::from("gift_bytes_view_t"),
        AbiType::RecordRef(name) | AbiType::EnumRef(name) => {
            format!("gift_{pkg_snake}_{}_t", to_snake_case(name))
        }
    }
}

fn abi_type_to_wit(ty: &AbiType) -> String {
    match ty {
        AbiType::Bool => String::from("bool"),
        AbiType::I32 => String::from("s32"),
        AbiType::I64 => String::from("s64"),
        AbiType::U32 => String::from("u32"),
        AbiType::U64 => String::from("u64"),
        AbiType::BytesPtrLen => String::from("list<u8>"),
        AbiType::Utf8PtrLen => String::from("string"),
        AbiType::RecordRef(name) | AbiType::EnumRef(name) => to_kebab_case(name),
    }
}

// ============================================================================
// #38 Cross-Language Zero-Unwind Panic Firewall
// ============================================================================

/// Payload-free numeric error codes returned across every C-ABI and WIT boundary.
/// Any Rust panic caught by the firewall is unconditionally folded into `PanicContained` (1)
/// and its payload is dropped inside the Rust boundary.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FfiErrorCode {
    Ok = 0,
    PanicContained = 1,
    InvalidArgument = 2,
    NullPointer = 3,
    BufferTooSmall = 4,
    AbiVersionMismatch = 5,
    InternalFault = 6,
}

impl FfiErrorCode {
    /// Converts the error code into its wire-stable `i32` discriminant.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Reconstructs an `FfiErrorCode` from a raw `i32` discriminant.
    pub const fn from_i32(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Ok),
            1 => Some(Self::PanicContained),
            2 => Some(Self::InvalidArgument),
            3 => Some(Self::NullPointer),
            4 => Some(Self::BufferTooSmall),
            5 => Some(Self::AbiVersionMismatch),
            6 => Some(Self::InternalFault),
            _ => None,
        }
    }

    /// Returns `true` iff this code represents success (`Ok`).
    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }
}

impl fmt::Display for FfiErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => f.write_str("GIFT_FFI_OK(0)"),
            Self::PanicContained => f.write_str("GIFT_FFI_PANIC_CONTAINED(1)"),
            Self::InvalidArgument => f.write_str("GIFT_FFI_INVALID_ARGUMENT(2)"),
            Self::NullPointer => f.write_str("GIFT_FFI_NULL_POINTER(3)"),
            Self::BufferTooSmall => f.write_str("GIFT_FFI_BUFFER_TOO_SMALL(4)"),
            Self::AbiVersionMismatch => f.write_str("GIFT_FFI_ABI_VERSION_MISMATCH(5)"),
            Self::InternalFault => f.write_str("GIFT_FFI_INTERNAL_FAULT(6)"),
        }
    }
}

/// Generated zero-unwind Rust 2024 FFI shim sources for C-ABI and WIT exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroUnwindShimArtifacts {
    pub c_ffi_shim_rs: String,
    pub wit_shim_rs: String,
    pub wrapped_exports: Vec<String>,
}

/// Executes a fallible Rust closure inside the zero-unwind panic firewall.
/// Any panic is intercepted via `std::panic::catch_unwind`, its payload is immediately
/// dropped (never leaked across the boundary), and `Err(FfiErrorCode::PanicContained)` is returned.
pub fn firewall_execute<T, F>(f: F) -> Result<T, FfiErrorCode>
where
    F: FnOnce() -> Result<T, FfiErrorCode> + UnwindSafe,
{
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(inner_result) => inner_result,
        Err(panic_payload) => {
            drop(panic_payload);
            Err(FfiErrorCode::PanicContained)
        }
    }
}

/// Emits deterministic Rust 2024 C-ABI and WIT zero-unwind shim modules wrapping every
/// function in `schema` with `std::panic::catch_unwind` and payload-free `FfiErrorCode` folding.
pub fn emit_zero_unwind_ffi_shim(schema: &AbiExportSchema) -> ZeroUnwindShimArtifacts {
    let pkg_snake = to_snake_case(&schema.package);
    let mut c_shim = String::new();
    let mut wit_shim = String::new();
    let mut wrapped_exports = Vec::new();

    let _ = writeln!(
        c_shim,
        "// Generated by Gift Zero-Unwind Panic Firewall (Rust 2024)"
    );
    let _ = writeln!(
        c_shim,
        "// Package: {}:{}@{}",
        schema.namespace, schema.package, schema.version
    );
    c_shim.push_str("use std::panic::{self, AssertUnwindSafe};\n\n");
    c_shim.push_str("#[repr(i32)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\n");
    c_shim.push_str("pub enum FfiErrorCode {\n");
    c_shim.push_str("    Ok = 0,\n");
    c_shim.push_str("    PanicContained = 1,\n");
    c_shim.push_str("    InvalidArgument = 2,\n");
    c_shim.push_str("    NullPointer = 3,\n");
    c_shim.push_str("    BufferTooSmall = 4,\n");
    c_shim.push_str("    AbiVersionMismatch = 5,\n");
    c_shim.push_str("    InternalFault = 6,\n");
    c_shim.push_str("}\n\n");

    let _ = writeln!(
        wit_shim,
        "// Generated by Gift Zero-Unwind WIT Panic Firewall (Rust 2024)"
    );
    let _ = writeln!(
        wit_shim,
        "// Package: {}:{}@{}",
        schema.namespace, schema.package, schema.version
    );
    wit_shim.push_str("use std::panic::{self, AssertUnwindSafe};\n\n");

    for (fn_name, func) in &schema.functions {
        let fn_snake = to_snake_case(fn_name);
        let c_symbol = format!("gift_{pkg_snake}_{fn_snake}");
        wrapped_exports.push(c_symbol.clone());

        let mut c_params = Vec::new();
        let mut call_args = Vec::new();
        for p in &func.params {
            let p_snake = to_snake_case(&p.name);
            c_params.push(format!("{p_snake}: {}", abi_type_to_rust_ffi(&p.ty)));
            call_args.push(p_snake);
        }
        if let Some(ret) = &func.return_ty {
            c_params.push(format!("out_result: *mut {}", abi_type_to_rust_ffi(ret)));
        }

        let _ = writeln!(c_shim, "#[unsafe(no_mangle)]");
        let _ = writeln!(
            c_shim,
            "pub extern \"C\" fn {c_symbol}({}) -> i32 {{",
            c_params.join(", ")
        );
        if func.return_ty.is_some() {
            c_shim.push_str("    if out_result.is_null() {\n");
            c_shim.push_str("        return FfiErrorCode::NullPointer as i32;\n");
            c_shim.push_str("    }\n");
        }
        c_shim.push_str("    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {\n");
        let _ = writeln!(
            c_shim,
            "        crate::impl_{fn_snake}({})",
            call_args.join(", ")
        );
        c_shim.push_str("    }));\n");
        c_shim.push_str("    match outcome {\n");
        if func.return_ty.is_some() {
            c_shim.push_str("        Ok(Ok(val)) => {\n");
            c_shim.push_str(
                "            // SAFETY: null check performed above; caller owns out_result.\n",
            );
            c_shim.push_str("            unsafe { *out_result = val; }\n");
            c_shim.push_str("            FfiErrorCode::Ok as i32\n");
            c_shim.push_str("        }\n");
        } else {
            c_shim.push_str("        Ok(Ok(())) => FfiErrorCode::Ok as i32,\n");
        }
        c_shim.push_str("        Ok(Err(code)) => code as i32,\n");
        c_shim.push_str("        Err(payload) => {\n");
        c_shim.push_str("            drop(payload);\n");
        c_shim.push_str("            FfiErrorCode::PanicContained as i32\n");
        c_shim.push_str("        }\n");
        c_shim.push_str("    }\n");
        c_shim.push_str("}\n\n");

        // WIT zero-unwind wrapper (pure safe Rust, returns Result<T, i32>)
        let wit_params: Vec<String> = func
            .params
            .iter()
            .map(|p| {
                format!(
                    "{}: {}",
                    to_snake_case(&p.name),
                    abi_type_to_rust_wit(&p.ty)
                )
            })
            .collect();
        let wit_ret = match &func.return_ty {
            Some(ret) => abi_type_to_rust_wit(ret),
            None => String::from("()"),
        };
        let _ = writeln!(
            wit_shim,
            "pub fn wit_{fn_snake}({}) -> Result<{wit_ret}, i32> {{",
            wit_params.join(", ")
        );
        wit_shim.push_str("    match panic::catch_unwind(AssertUnwindSafe(|| {\n");
        let _ = writeln!(
            wit_shim,
            "        crate::impl_{fn_snake}({})",
            call_args.join(", ")
        );
        wit_shim.push_str("    })) {\n");
        wit_shim.push_str("        Ok(Ok(val)) => Ok(val),\n");
        wit_shim.push_str("        Ok(Err(code)) => Err(code as i32),\n");
        wit_shim.push_str("        Err(payload) => {\n");
        wit_shim.push_str("            drop(payload);\n");
        wit_shim.push_str("            Err(1)\n");
        wit_shim.push_str("        }\n");
        wit_shim.push_str("    }\n");
        wit_shim.push_str("}\n\n");
    }

    ZeroUnwindShimArtifacts {
        c_ffi_shim_rs: c_shim,
        wit_shim_rs: wit_shim,
        wrapped_exports,
    }
}

fn abi_type_to_rust_ffi(ty: &AbiType) -> String {
    match ty {
        AbiType::Bool => String::from("bool"),
        AbiType::I32 => String::from("i32"),
        AbiType::I64 => String::from("i64"),
        AbiType::U32 => String::from("u32"),
        AbiType::U64 => String::from("u64"),
        AbiType::BytesPtrLen | AbiType::Utf8PtrLen => String::from("GiftBytesView"),
        AbiType::RecordRef(name) | AbiType::EnumRef(name) => to_pascal_case(name),
    }
}

fn abi_type_to_rust_wit(ty: &AbiType) -> String {
    match ty {
        AbiType::Bool => String::from("bool"),
        AbiType::I32 => String::from("i32"),
        AbiType::I64 => String::from("i64"),
        AbiType::U32 => String::from("u32"),
        AbiType::U64 => String::from("u64"),
        AbiType::BytesPtrLen => String::from("Vec<u8>"),
        AbiType::Utf8PtrLen => String::from("String"),
        AbiType::RecordRef(name) | AbiType::EnumRef(name) => to_pascal_case(name),
    }
}

// ============================================================================
// Pure Deterministic String & Parsing Helpers
// ============================================================================

fn is_valid_ascii_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn strip_c_style_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

fn strip_sql_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let trimmed = match line.find("--") {
            Some(idx) => &line[..idx],
            None => line,
        };
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

fn strip_leading_rust_attrs(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim_start();
        if let Some(after_hash) = trimmed.strip_prefix("#[")
            && let Some(end_idx) = after_hash.find(']')
        {
            s = &after_hash[end_idx + 1..];
            continue;
        }
        return trimmed;
    }
}

fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level(s: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut start = 0usize;

    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            c if c == delimiter && angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                parts.push(&s[start..idx]);
                start = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    if start <= s.len() {
        parts.push(&s[start..]);
    }
    parts
}

fn strip_generic_wrapper<'a>(ty: &'a str, wrapper: &str) -> Option<&'a str> {
    let rest = ty.strip_prefix(wrapper)?.trim_start();
    let inner = rest.strip_prefix('<')?.strip_suffix('>')?;
    Some(inner.trim())
}

fn to_snake_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev_is_lower_or_digit = false;
    for ch in s.chars() {
        if ch == '-' || ch == ' ' || ch == '.' {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            prev_is_lower_or_digit = false;
        } else if ch.is_ascii_uppercase() {
            if prev_is_lower_or_digit && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_is_lower_or_digit = false;
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_is_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        }
    }
    out
}

fn to_pascal_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut capitalize_next = true;
    for ch in s.chars() {
        if ch == '_' || ch == '-' || ch == ' ' || ch == '.' {
            capitalize_next = true;
        } else if capitalize_next {
            out.push(ch.to_ascii_uppercase());
            capitalize_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_kebab_case(s: &str) -> String {
    to_snake_case(s).replace('_', "-")
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

// ============================================================================
// Unit Tests (#35–#38)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_abi_v1() -> AbiExportSchema {
        let mut records = BTreeMap::new();
        records.insert(
            String::from("TransferOrder"),
            AbiRecord {
                name: String::from("TransferOrder"),
                fields: vec![
                    AbiField {
                        name: String::from("order_id"),
                        ty: AbiType::U64,
                    },
                    AbiField {
                        name: String::from("amount_minor"),
                        ty: AbiType::I64,
                    },
                ],
            },
        );

        let mut enums = BTreeMap::new();
        enums.insert(
            String::from("OrderStatus"),
            AbiEnum {
                name: String::from("OrderStatus"),
                variants: vec![
                    AbiVariant {
                        name: String::from("Pending"),
                        tag: 0,
                        payload: None,
                    },
                    AbiVariant {
                        name: String::from("Settled"),
                        tag: 1,
                        payload: None,
                    },
                ],
            },
        );

        let mut functions = BTreeMap::new();
        functions.insert(
            String::from("submit_order"),
            AbiFunction {
                name: String::from("submit_order"),
                params: vec![AbiField {
                    name: String::from("order"),
                    ty: AbiType::RecordRef(String::from("TransferOrder")),
                }],
                return_ty: Some(AbiType::EnumRef(String::from("OrderStatus"))),
            },
        );

        AbiExportSchema {
            namespace: String::from("gift"),
            package: String::from("ledger"),
            version: AbiVersion {
                major: 1,
                minor: 0,
                patch: 0,
            },
            records,
            enums,
            functions,
        }
    }

    // ---- #35 Legacy Codebase Lifter Tests ----

    #[test]
    fn test_lift_rust_struct_wraps_secret_and_lifts_float_to_decimal() {
        let src = r#"
            #[derive(Debug)]
            pub struct PaymentRecord {
                pub id: u64,
                pub customer_email: String,
                pub amount: f64,
                pub memo: Option<String>,
            }
        "#;
        let opts = LiftOptions {
            module_name: String::from("payments"),
            emit_port_contract: true,
            wrap_sensitive_as_secret: true,
        };
        let skel = lift_to_gift_skeleton(LiftSourceKind::RustStruct, src, &opts)
            .expect("rust struct should lift");
        assert_eq!(skel.types.len(), 1);
        assert_eq!(skel.decide_hole_count, 1);
        assert_eq!(skel.warnings.len(), 1);
        assert!(skel.warnings[0].contains("W-LIFT-FLOAT-TO-DECIMAL"));
        assert!(skel.gift_source.contains("type PaymentRecord = {"));
        assert!(skel.gift_source.contains("customer_email: Secret<Text>,"));
        assert!(skel.gift_source.contains("amount: Decimal,"));
        assert!(skel.gift_source.contains("port LegacyPaymentRecordPort"));
        assert!(skel.gift_source.contains("decide("));
        assert!(!skel.gift_source.contains('@'));
    }

    #[test]
    fn test_lift_sql_ddl_nullability_and_types() {
        let ddl = r#"
            -- Legacy ledger table
            CREATE TABLE ledger_entries (
                entry_id BIGINT PRIMARY KEY,
                account_iban VARCHAR(34) NOT NULL,
                balance NUMERIC(18, 2) NOT NULL,
                note TEXT
            );
        "#;
        let skel = lift_to_gift_skeleton(LiftSourceKind::SqlDdl, ddl, &LiftOptions::default())
            .expect("sql ddl should lift");
        assert_eq!(skel.types.len(), 1);
        assert_eq!(skel.types[0].name, "LedgerEntries");
        assert!(skel.gift_source.contains("entry_id: Int,"));
        assert!(skel.gift_source.contains("account_iban: Secret<Text>,"));
        assert!(skel.gift_source.contains("balance: Decimal,"));
        assert!(skel.gift_source.contains("note: Option<Text>,"));
    }

    #[test]
    fn test_lift_openapi_json_components_schemas() {
        let spec = r#"{
            "openapi": "3.1.0",
            "components": {
                "schemas": {
                    "UserAccount": {
                        "type": "object",
                        "required": ["id", "password_hash"],
                        "properties": {
                            "id": { "type": "integer" },
                            "password_hash": { "type": "string" },
                            "created_at": { "type": "string", "format": "date-time" }
                        }
                    }
                }
            }
        }"#;
        let skel =
            lift_to_gift_skeleton(LiftSourceKind::OpenApiJson, spec, &LiftOptions::default())
                .expect("openapi json should lift");
        assert_eq!(skel.types.len(), 1);
        assert_eq!(skel.types[0].name, "UserAccount");
        assert!(skel.gift_source.contains("id: Int,"));
        assert!(skel.gift_source.contains("password_hash: Secret<Text>,"));
        assert!(skel.gift_source.contains("created_at: Option<Timestamp>,"));
    }

    #[test]
    fn test_lift_protobuf_message() {
        let proto = r#"
            message SettlementEvent {
                uint64 seq = 1;
                repeated string tags = 2;
                optional double fee = 3;
            }
        "#;
        let skel = lift_to_gift_skeleton(LiftSourceKind::Protobuf, proto, &LiftOptions::default())
            .expect("protobuf should lift");
        assert_eq!(skel.types.len(), 1);
        assert!(skel.gift_source.contains("seq: Nat,"));
        assert!(skel.gift_source.contains("tags: List<Text>,"));
        assert!(skel.gift_source.contains("fee: Option<Decimal>,"));
        assert_eq!(skel.warnings.len(), 1);
    }

    // ---- #36 Production Shadow-Diff Comparator Tests ----

    #[test]
    fn test_shadow_diff_issues_cutover_certificate_on_zero_divergence() {
        let mut payload = BTreeMap::new();
        payload.insert(String::from("status"), String::from("SETTLED"));
        payload.insert(
            String::from("customer_email"),
            String::from("alice@example.com"),
        );

        let rec = ShadowRecord {
            magic: GFTREC01_MAGIC.to_string(),
            stream_id: String::from("shard-0"),
            sequence: 1,
            operation: String::from("settle"),
            payload,
            secret_fields: BTreeSet::new(),
        };

        let report = compare_shadow_streams(
            std::slice::from_ref(&rec),
            std::slice::from_ref(&rec),
            &BTreeSet::new(),
        );
        assert!(report.is_cutover_ready());
        assert_eq!(report.matched_records, 1);
        assert_eq!(report.redacted_field_count, 1);
        let cert = report.certificate.expect("certificate must be issued");
        assert!(cert.certificate_id.starts_with("GFTCUT-"));
        assert_eq!(cert.legacy_stream_sha256, cert.gift_stream_sha256);
    }

    #[test]
    fn test_shadow_diff_redacts_secret_divergence_and_blocks_cutover() {
        let mut leg_payload = BTreeMap::new();
        leg_payload.insert(
            String::from("api_key"),
            String::from("sk_live_LEGACY_SECRET"),
        );
        let mut gif_payload = BTreeMap::new();
        gif_payload.insert(String::from("api_key"), String::from("sk_live_GIFT_SECRET"));

        let leg = ShadowRecord {
            magic: GFTREC01_MAGIC.to_string(),
            stream_id: String::from("shard-1"),
            sequence: 42,
            operation: String::from("auth"),
            payload: leg_payload,
            secret_fields: BTreeSet::new(),
        };
        let gif = ShadowRecord {
            magic: GFTREC01_MAGIC.to_string(),
            stream_id: String::from("shard-1"),
            sequence: 42,
            operation: String::from("auth"),
            payload: gif_payload,
            secret_fields: BTreeSet::new(),
        };

        let report = compare_shadow_streams(&[leg], &[gif], &BTreeSet::new());
        assert!(!report.is_cutover_ready());
        assert!(report.certificate.is_none());
        assert_eq!(report.divergences.len(), 1);
        match &report.divergences[0].kind {
            DivergenceKind::FieldValueMismatch {
                field,
                legacy_value,
                gift_value,
            } => {
                assert_eq!(field, "api_key");
                assert!(legacy_value.starts_with(REDACTED_PREFIX));
                assert!(gift_value.starts_with(REDACTED_PREFIX));
                assert!(!legacy_value.contains("LEGACY_SECRET"));
                assert!(!gift_value.contains("GIFT_SECRET"));
            }
            other => panic!("unexpected divergence kind: {other:?}"),
        }
    }

    // ---- #37 C Header & Versioned WIT Monotonic ABI Evolution Tests ----

    #[test]
    fn test_emit_c_header_and_wit_consistency() {
        let schema = sample_abi_v1();
        let artifacts = emit_c_header_and_wit(&schema);
        assert!(
            artifacts
                .c_header
                .contains("#ifndef GIFT_ABI_GIFT_LEDGER_H")
        );
        assert!(artifacts.c_header.contains("GIFT_FFI_PANIC_CONTAINED = 1"));
        assert!(artifacts
            .c_header
            .contains("int32_t gift_ledger_submit_order(gift_ledger_transfer_order_t order, gift_ledger_order_status_t* out_result);"));
        assert!(
            artifacts
                .wit_interface
                .contains("package gift:ledger@1.0.0;")
        );
        assert!(
            artifacts.wit_interface.contains(
                "submit-order: func(order: transfer-order) -> result<order-status, s32>;"
            )
        );
        assert_eq!(artifacts.schema_sha256.len(), 64);
    }

    #[test]
    fn test_monotonic_abi_evolution_allows_additive_minor_upgrade() {
        let v1 = sample_abi_v1();
        let mut v1_1 = v1.clone();
        v1_1.version.minor = 1;
        v1_1.records
            .get_mut("TransferOrder")
            .expect("record exists")
            .fields
            .push(AbiField {
                name: String::from("idempotency_key"),
                ty: AbiType::Utf8PtrLen,
            });
        v1_1.enums
            .get_mut("OrderStatus")
            .expect("enum exists")
            .variants
            .push(AbiVariant {
                name: String::from("Cancelled"),
                tag: 2,
                payload: None,
            });

        assert!(verify_monotonic_abi_evolution(&v1, &v1_1).is_ok());
    }

    #[test]
    fn test_monotonic_abi_evolution_rejects_breaking_changes() {
        let v1 = sample_abi_v1();
        let mut broken = v1.clone();
        broken.version.minor = 1;
        // Break field type in TransferOrder
        broken
            .records
            .get_mut("TransferOrder")
            .expect("record exists")
            .fields[1]
            .ty = AbiType::U32;
        // Break variant tag in OrderStatus
        broken
            .enums
            .get_mut("OrderStatus")
            .expect("enum exists")
            .variants[1]
            .tag = 99;
        // Remove exported function
        broken.functions.remove("submit_order");

        let violations = verify_monotonic_abi_evolution(&v1, &broken)
            .expect_err("breaking changes must be rejected");
        assert_eq!(violations.len(), 3);
        for v in &violations {
            assert_eq!(v.code, ERR_ABI_BREAKING_CHANGE);
        }
    }

    // ---- #38 Cross-Language Zero-Unwind Panic Firewall Tests ----

    #[test]
    fn test_firewall_execute_contains_panic_with_zero_payload_leak() {
        let ok_res = firewall_execute(|| Ok(42i64));
        assert_eq!(ok_res, Ok(42i64));

        let panic_res: Result<i64, FfiErrorCode> = firewall_execute(|| {
            panic!("TOP_SECRET_INTERNAL_STACK_DETAIL");
        });
        assert_eq!(panic_res, Err(FfiErrorCode::PanicContained));
        assert_eq!(FfiErrorCode::PanicContained.as_i32(), 1);
        assert_eq!(
            FfiErrorCode::from_i32(1),
            Some(FfiErrorCode::PanicContained)
        );
    }

    #[test]
    fn test_emit_zero_unwind_ffi_shim_wraps_all_exports() {
        let schema = sample_abi_v1();
        let shim = emit_zero_unwind_ffi_shim(&schema);
        assert_eq!(
            shim.wrapped_exports,
            vec![String::from("gift_ledger_submit_order")]
        );
        assert!(shim.c_ffi_shim_rs.contains("#[unsafe(no_mangle)]"));
        assert!(
            shim.c_ffi_shim_rs
                .contains("panic::catch_unwind(AssertUnwindSafe(")
        );
        assert!(
            shim.c_ffi_shim_rs
                .contains("FfiErrorCode::PanicContained as i32")
        );
        assert!(
            shim.c_ffi_shim_rs
                .contains("FfiErrorCode::NullPointer as i32")
        );
        assert!(shim.wit_shim_rs.contains("pub fn wit_submit_order("));
        assert!(
            shim.wit_shim_rs
                .contains("panic::catch_unwind(AssertUnwindSafe(")
        );
    }
}
