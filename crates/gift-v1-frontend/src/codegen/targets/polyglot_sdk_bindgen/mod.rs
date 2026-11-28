//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Zero-Drift Polyglot SDK & API Contract Generation (`giftc bindgen`) for Gift v1.0.
//!
//! Extracts `design` state machines (states, events, event parameters, and `spec`
//! invariants), `fn` signatures (generics, parameters, return types, effects), and
//! user-defined `type`/`struct`/`enum` declarations from Gift v1.0 `.gift` sources,
//! then deterministically emits four synchronized contract artifacts:
//!
//!   OpenAPI 3.1.0 JSON specification (`paths` + `components.schemas`)
//!
//!   Protobuf v3 (`syntax = "proto3";`) message, enum, and service definitions
//!
//!   TypeScript `.d.ts` strict interfaces, discriminated unions, and client signatures
//!
//!   Python 3.11+ `@dataclass(frozen=True)` typed models and `Protocol` clients
//!
//! Guarantees:
//!
//!   Pure Rust 2024 `std` only (zero external crate dependencies)
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections


use std::collections::{BTreeMap, BTreeSet};

mod emit_openapi;
mod emit_protobuf;
mod emit_python;
mod emit_typescript;
mod parser;
mod tokenizer;
mod type_naming;

#[cfg(test)]
mod tests;

use emit_openapi::emit_openapi_3_1_json;
use emit_protobuf::emit_protobuf_v3;
use emit_python::emit_python_typed_py;
use emit_typescript::emit_typescript_dts;
use parser::Parser;
use tokenizer::tokenize;

// ============================================================================
// Public Contract Bundle & Extracted IR
// ============================================================================

/// Complete deterministic Polyglot SDK & API Contract bundle emitted by `giftc bindgen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolyglotBundle {
    pub openapi_3_1_json: String,
    pub protobuf_v3: String,
    pub typescript_dts: String,
    pub python_typed_py: String,
}

/// A single named, typed field or parameter in a Gift v1.0 contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContractField {
    pub name: String,
    pub gift_type: String,
}

/// Kind of user-defined Gift type declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypeDeclKind {
    Struct,
    Enum,
}

/// Extracted `type`, `struct`, or `enum` declaration from a `.gift` module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypeContract {
    pub name: String,
    pub kind: TypeDeclKind,
    pub members: Vec<ContractField>,
}

/// Extracted `on <Event>(...) [when <guard>]` event handler inside a `design`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignEventContract {
    pub name: String,
    pub params: Vec<ContractField>,
    pub guard: Option<String>,
}

/// Extracted `design` state machine contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignContract {
    pub name: String,
    pub module_name: String,
    pub source_file: String,
    pub states: Vec<ContractField>,
    pub events: Vec<DesignEventContract>,
    pub invariants: Vec<String>,
}

/// Extracted `fn` signature contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FnContract {
    pub name: String,
    pub module_name: String,
    pub source_file: String,
    pub generics: Vec<String>,
    pub params: Vec<ContractField>,
    pub return_type: String,
    pub effects: Vec<String>,
}

/// Canonical intermediate representation extracted from all `.gift` files in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractIr {
    pub project_name: String,
    pub types: Vec<TypeContract>,
    pub designs: Vec<DesignContract>,
    pub functions: Vec<FnContract>,
}

// ============================================================================
// Public Entry Points
// ============================================================================

/// Deterministically extracts all `design` state machines, `fn` signatures, and
/// `type`/`struct`/`enum` definitions from `.gift` source files and emits a
/// synchronized `PolyglotBundle` (OpenAPI 3.1.0 JSON, Protobuf v3, TypeScript `.d.ts`,
/// and Python 3.11+ `@dataclass(frozen=True)`).
pub fn generate_polyglot_contracts(
    project_name: &str,
    files: &BTreeMap<String, String>,
) -> PolyglotBundle {
    let ir = extract_contract_ir(project_name, files);
    let known_types = collect_known_types(&ir);

    PolyglotBundle {
        openapi_3_1_json: emit_openapi_3_1_json(&ir, &known_types),
        protobuf_v3: emit_protobuf_v3(&ir, &known_types),
        typescript_dts: emit_typescript_dts(&ir, &known_types),
        python_typed_py: emit_python_typed_py(&ir, &known_types),
    }
}

/// Extracts the canonical `ContractIr` from a deterministic map of `(path -> source)`.
pub fn extract_contract_ir(project_name: &str, files: &BTreeMap<String, String>) -> ContractIr {
    let mut types_by_name: BTreeMap<String, TypeContract> = BTreeMap::new();
    let mut designs: Vec<DesignContract> = Vec::new();
    let mut functions: Vec<FnContract> = Vec::new();

    for (path, source) in files {
        if !is_gift_source_path(path) {
            continue;
        }
        let tokens = tokenize(source);
        let mut parser = Parser::new(tokens, path);
        let extracted = parser.parse_file();

        for ty in extracted.types {
            types_by_name.entry(ty.name.clone()).or_insert(ty);
        }
        designs.extend(extracted.designs);
        functions.extend(extracted.functions);
    }

    designs.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    functions.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.source_file.cmp(&b.source_file))
    });

    let sanitized_project = if project_name.trim().is_empty() {
        "gift_project".to_string()
    } else {
        project_name.trim().to_string()
    };

    ContractIr {
        project_name: sanitized_project,
        types: types_by_name.into_values().collect(),
        designs,
        functions,
    }
}

fn is_gift_source_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".gift") || !path.contains('.')
}

fn collect_known_types(ir: &ContractIr) -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    for ty in &ir.types {
        known.insert(ty.name.clone());
    }
    for design in &ir.designs {
        known.insert(format!("{}State", design.name));
    }
    known
}

