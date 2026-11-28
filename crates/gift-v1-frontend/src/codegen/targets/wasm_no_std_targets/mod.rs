//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Multi-Target Deployment Codegen for Gift v1.0:
//!
//!   **Wasm / Edge (`wasm32-wasip2` Component Model WIT + Zero-WASI 5-cap Policy JSON)**
//!
//!   **Embedded `#![no_std]` (ARM Cortex-M / RISC-V / Industrial PLC)**
//!
//! Guarantees:
//!
//!   Pure `std` only (zero external crate dependencies)
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap` / `HashSet`)
//!
//!   Rust 2024 clean (zero `gen` identifiers, zero compiler warnings)
//!
//!   Hard `PTR = 4` (32-bit) stack budget enforcement (`<= 16_384` bytes)

mod analysis;
mod emit_embedded;
mod emit_wasm;
mod helpers;
mod parser;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use analysis::{
    compute_and_verify_ptr4_stack_bytes, compute_schema_fingerprint,
    resolve_zero_wasi_capabilities,
};
use emit_embedded::emit_embedded_no_std_rs;
use emit_wasm::{emit_wasm_policy_json, emit_wasm_wit};
use parser::{build_primary_design, parse_tokens_into_model, tokenize_source};

/// Pointer width in bytes for 32-bit Wasm (`wasm32-wasip2`) and embedded MCUs (Cortex-M / RISC-V).
pub const PTR4_BYTES: usize = 4;

/// Maximum worst-case stack budget in bytes for `core_m0` / `step_in_place` on 32-bit targets.
pub const MAX_PTR4_STACK_BYTES: usize = 16_384;

/// Fixed outbox capacity emitted in the `#![no_std]` embedded module.
pub const EMBEDDED_OUTBOX_CAPACITY: usize = 16;

/// Maximum number of capabilities permitted under the Zero-WASI 5-cap policy.
pub const ZERO_WASI_MAX_CAPABILITIES: usize = 5;

/// Diagnostic error code for invalid or empty project names.
pub const ERR_TARGET_INVALID_PROJECT: &str = "E-TARGET-INVALID-PROJECT";

/// Diagnostic error code for empty source file maps.
pub const ERR_TARGET_EMPTY_FILES: &str = "E-TARGET-EMPTY-FILES";

/// Diagnostic error code for forbidden `@` attributes in Gift v1 sources.
pub const ERR_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";

/// Diagnostic error code when the 32-bit `PTR=4` stack budget exceeds `MAX_PTR4_STACK_BYTES`.
pub const ERR_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";

/// Diagnostic error code when direct or mutual recursion is detected in `core_m0` functions.
pub const ERR_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";

/// Generated multi-target deployment artifacts for Wasm/Edge and Embedded `#![no_std]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiTargetArtifacts {
    /// WebAssembly Component Model WIT (`package gift:...; interface ...; world ...`).
    pub wasm_wit: String,
    /// Zero-WASI 5-capability JSON deployment policy for `wasm32-wasip2`.
    pub wasm_policy_json: String,
    /// Standalone `#![no_std]` `#![forbid(unsafe_code)]` Rust 2024 embedded module.
    pub embedded_no_std_rs: String,
    /// Conservative 32-bit (`PTR=4`) worst-case stack usage in bytes (`<= 16_384`).
    pub ptr4_stack_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedField {
    name: String,
    ty: String,
    init_value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedRecord {
    name: String,
    fields: Vec<ParsedField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedTransition {
    cmd_name: String,
    param_name: Option<String>,
    param_ty: Option<String>,
    guard_raw: Option<String>,
    updates: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedDesign {
    name: String,
    states: Vec<ParsedField>,
    transitions: Vec<ParsedTransition>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedFn {
    name: String,
    is_pub: bool,
    params: Vec<(String, String)>,
    ret_ty: Option<String>,
    effects: BTreeSet<String>,
    body_tokens: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ExtractedModel {
    modules: BTreeSet<String>,
    uses: BTreeSet<String>,
    effects: BTreeSet<String>,
    records: Vec<ParsedRecord>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFn>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WasiCapabilitySpec {
    id: &'static str,
    wasi_interface: &'static str,
    mode: &'static str,
    enabled: bool,
    reason: &'static str,
}

/// Emits multi-target deployment artifacts for **Wasm/Edge (`wasm32-wasip2` WIT + Zero-WASI 5-cap policy)**
/// and **Embedded `#![no_std]` (Cortex-M / RISC-V / Industrial PLC)** from Gift v1 source files.
pub fn emit_multi_target_artifacts(
    project_name: &str,
    files: &BTreeMap<String, String>,
) -> Result<MultiTargetArtifacts, String> {
    let trimmed_project = project_name.trim();
    if trimmed_project.is_empty() || !trimmed_project.chars().any(|ch| ch.is_ascii_alphanumeric()) {
        return Err(format!(
            "{ERR_TARGET_INVALID_PROJECT}: project_name `{project_name}` must contain at least one ASCII alphanumeric character"
        ));
    }
    if files.is_empty() {
        return Err(format!(
            "{ERR_TARGET_EMPTY_FILES}: at least one Gift source file is required"
        ));
    }

    let mut model = ExtractedModel::default();
    for (file_path, source) in files {
        let tokens = tokenize_source(file_path, source)?;
        parse_tokens_into_model(&tokens, &mut model);
    }

    // Ensure a canonical primary design exists for deterministic WIT + embedded lowering.
    let primary_design = build_primary_design(trimmed_project, &model);
    let capabilities = resolve_zero_wasi_capabilities(&model);
    let schema_fp = compute_schema_fingerprint(trimmed_project, &model, &primary_design);

    // Compute and verify 32-bit (PTR=4) worst-case stack budget (<= 16_384 bytes).
    let ptr4_stack_bytes = compute_and_verify_ptr4_stack_bytes(&model, &primary_design)?;

    let wasm_wit = emit_wasm_wit(
        trimmed_project,
        &model,
        &primary_design,
        &capabilities,
        schema_fp,
        ptr4_stack_bytes,
    );
    let wasm_policy_json =
        emit_wasm_policy_json(trimmed_project, &capabilities, schema_fp, ptr4_stack_bytes);
    let embedded_no_std_rs = emit_embedded_no_std_rs(
        trimmed_project,
        &primary_design,
        schema_fp,
        ptr4_stack_bytes,
    );

    Ok(MultiTargetArtifacts {
        wasm_wit,
        wasm_policy_json,
        embedded_no_std_rs,
        ptr4_stack_bytes,
    })
}
