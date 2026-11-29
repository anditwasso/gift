// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Unified 6-Stage Single-Spine Multi-Target Emitter for Gift v1.0.
//!
//! Integrates [`crate::wasm_no_std_targets`], [`crate::three_zone_rust0`], and
//! [`crate::polyglot_sdk_bindgen`] directly into the 6-Stage Single-Spine pipeline
//! ([`crate::spine_driver`]) so any verified single-file or multi-file `.gift`
//! program deterministically emits:
//!
//!   Native Rust 2024 crate (`Cargo.toml` + `src/lib.rs`) via Stage 6A Rust-0,
//!
//!   `wasm32-wasip2` Component Model WIT world + Zero-WASI 5-cap policy +
//!   `TargetProfile::Wasm32` `#![no_std]` C-ABI boundary (`#[unsafe(no_mangle)] pub extern "C"`),
//!
//!   Embedded `#![no_std]` (`PTR=4`, `<= 16 KiB` static stack budget) ARM/RISC-V Rust crate,
//!
//!   Synchronized Polyglot contracts (OpenAPI 3.1 JSON, Protobuf v3,
//!    TypeScript `.d.ts`, Python typed stub).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections
//!
//!   Rust 2024 clean (no `gen` identifiers)

use std::collections::{BTreeMap, BTreeSet};

use crate::Program;
use crate::polyglot_sdk_bindgen::{PolyglotBundle, generate_polyglot_contracts};
use crate::single_spine_hir::{SemanticProjectIR, lower_to_semantic_hir};
use crate::spine_driver::{
    STAGE_1_2, STAGE_6_RUST0, SpineCheckReport, UnifiedDiagnostic, spine_build_source,
    spine_check_workspace,
};
use crate::spine_stage1_cst_hir::{SourceFile, SpineDiagnostic, lower_sources_to_resolved};
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::three_zone_rust0::{
    EntrypointDescriptor, ProgramProjection, ProjectionTopology, TargetProfile, project_program,
};
use crate::wasm_no_std_targets::{
    ERR_MEM_STACK_CYCLE, ERR_MEM_STACK_EXCEEDED, ERR_SYN_NO_AT_ATTR, ERR_TARGET_EMPTY_FILES,
    ERR_TARGET_INVALID_PROJECT, MAX_PTR4_STACK_BYTES, MultiTargetArtifacts,
    emit_multi_target_artifacts,
};

/// Canonical pipeline stage identifier for Stage 6 multi-target emission.
pub const STAGE_6_MULTITARGET: &str = "stage6_multitarget";

/// Diagnostic code emitted if the canonical HIR digest fails self-verification.
pub const ERR_HIR_DIGEST_MISMATCH: &str = "E-HIR-DIGEST-MISMATCH";

/// Diagnostic code emitted if the Zero-WASI capability policy fails validation.
pub const ERR_TARGET_POLICY_INVALID: &str = "E-TARGET-POLICY-INVALID";

/// Diagnostic code emitted when an `EmbeddedNoStd` (ARM/RISC-V) or `Wasm32` target
/// emits `main.rs`, `[[bin]]`, a `std::` reference, or omits `#![no_std]`.
pub const ERR_TARGET_NOSTD_VIOLATION: &str = "E-TARGET-NOSTD-VIOLATION";

/// Diagnostic code emitted when a `Wasm32` target violates the Rust 2024 C-ABI
/// boundary contract (`#[unsafe(no_mangle)] pub extern "C"`).
pub const ERR_TARGET_WASM_ABI_INVALID: &str = "E-TARGET-WASM-ABI-INVALID";

const ERR_E_CGN_RUST0_EMIT: &str = "E-CGN-RUST0-EMIT";
const ERR_E_TARGET_EMIT_FAILED: &str = "E-TARGET-EMIT-FAILED";
#[cfg(test)]
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

/// Complete, deterministically emitted multi-target artifact bundle produced
/// after full 6-Stage Single-Spine verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineMultiTargetBundle {
    pub check_report: crate::spine_driver::SpineCheckReport,
    pub rust0_artifact: crate::spine_stage6_rust0::SpineRustArtifact,
    pub wasm_wit: String,
    pub no_std_rs: String,
    pub max_stack_bytes_ptr4: usize,
    pub openapi_json: String,
    pub protobuf_proto: String,
    pub typescript_dts: String,
    pub python_pyi: String,
}

/// Runs the full 6-Stage Single-Spine verification + Rust-0 codegen pipeline on
/// a single `.gift` source file and deterministically emits native Rust 2024,
/// `wasm32-wasip2` WIT (with Zero-WASI capability policy validation),
/// embedded `#![no_std]` (`PTR=4`, `<= 16 KiB` static stack budget), and
/// synchronized polyglot contracts (OpenAPI 3.1, Protobuf v3, TypeScript `.d.ts`,
/// Python typed stub).
pub fn emit_spine_multitarget_bundle(
    project_name: &str,
    file_name: &str,
    source: &str,
) -> Result<SpineMultiTargetBundle, Vec<crate::spine_driver::UnifiedDiagnostic>> {
    // Stages 1..6A: Non-bypassable CST/HIR, THIR, MIR/Ownership/Maranget,
    // Wall 2 WP verification, and Rust-0 native crate emission.
    let built = spine_build_source(project_name, file_name, source)?;

    let mut file_map: BTreeMap<String, String> = BTreeMap::new();
    file_map.insert(file_name.to_owned(), source.to_owned());

    finalize_multitarget_bundle(
        project_name,
        file_name,
        built.check_report,
        built.rust_artifact,
        &file_map,
    )
}

/// Runs the full 6-Stage Single-Spine verification + Rust-0 codegen pipeline
/// across a multi-file `.gift` workspace and deterministically emits the
/// complete [`SpineMultiTargetBundle`].
pub fn emit_spine_multitarget_workspace(
    project_name: &str,
    files: &[SourceFile],
) -> Result<SpineMultiTargetBundle, Vec<UnifiedDiagnostic>> {
    if files.is_empty() {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_TARGET_EMPTY_FILES.to_owned(),
            stage: STAGE_6_MULTITARGET.to_owned(),
            file: "<workspace>".to_owned(),
            line: 1,
            col: 1,
            message: "at least one .gift source file is required for multi-target emission"
                .to_owned(),
            derivation: vec!["Stage 6 multi-target workspace input check failed".to_owned()],
            witness: None,
            fix_hint: "provide one or more .gift SourceFile entries".to_owned(),
        }]);
    }

    // Stages 1..5 across all workspace modules.
    let mut check_report = spine_check_workspace(files)?;

    // Stage 0 desugaring + Stage 1-2 resolution for deterministic topological merge.
    let mut desugared_files = Vec::with_capacity(files.len());
    for file in files {
        let canonical = match crate::surface_desugarer::desugar_surface_gift(&file.content) {
            Ok(rep) => rep.canonical_source,
            Err(_) => file.content.clone(),
        };
        desugared_files.push(SourceFile {
            path: file.path.clone(),
            content: canonical,
        });
    }

    let resolved = lower_sources_to_resolved(&desugared_files)
        .map_err(|diags| diags.into_iter().map(from_stage1_diag).collect::<Vec<_>>())?;

    let merged_program = merge_resolved_programs(&resolved);
    let primary_file = files
        .first()
        .map(|f| f.path.as_str())
        .unwrap_or("<workspace>");

    // Stage 6A: Native Rust 2024 crate emission.
    let rust0_artifact = emit_program_rust0(project_name, &merged_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_E_CGN_RUST0_EMIT.to_owned(),
            stage: STAGE_6_RUST0.to_owned(),
            file: primary_file.to_owned(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec!["Stage 6A Rust-0 workspace lowering failed".to_owned()],
            witness: None,
            fix_hint: "check generated function, record, enum, and design signatures".to_owned(),
        }]
    })?;
    check_report.stages_passed.push(STAGE_6_RUST0.to_owned());

    let mut file_map: BTreeMap<String, String> = BTreeMap::new();
    for file in files {
        file_map.insert(file.path.clone(), file.content.clone());
    }

    finalize_multitarget_bundle(
        project_name,
        primary_file,
        check_report,
        rust0_artifact,
        &file_map,
    )
}

/// Emits the Zero-WASI 5-capability JSON deployment policy for a verified
/// single-file `.gift` program alongside full 6-Stage Single-Spine checks.
pub fn emit_spine_wasm_policy_json(
    project_name: &str,
    file_name: &str,
    source: &str,
) -> Result<String, Vec<UnifiedDiagnostic>> {
    let _built = spine_build_source(project_name, file_name, source)?;
    let mut file_map: BTreeMap<String, String> = BTreeMap::new();
    file_map.insert(file_name.to_owned(), source.to_owned());

    let targets = emit_multi_target_artifacts(project_name, &file_map)
        .map_err(|msg| vec![map_target_error(file_name, msg)])?;
    validate_wasm_policy_json(file_name, &targets.wasm_policy_json)?;
    validate_embedded_no_std_source(file_name, &targets.embedded_no_std_rs)?;
    Ok(targets.wasm_policy_json)
}

/// Runs the full 6-Stage Single-Spine verification pipeline and projects a verified
/// `.gift` source file for a specific [`TargetProfile`] (`Native`, `EmbeddedNoStd`
/// for ARM/RISC-V, or `Wasm32`), enforcing fail-closed `#![no_std]` and Wasm C-ABI
/// boundary gates (`#[unsafe(no_mangle)] pub extern "C"`).
pub fn emit_spine_target_profile_artifacts(
    project_name: &str,
    file_name: &str,
    source: &str,
    topology: ProjectionTopology,
    profile: TargetProfile,
) -> Result<ProgramProjection, Vec<UnifiedDiagnostic>> {
    let _built = spine_build_source(project_name, file_name, source)?;
    let canonical = match crate::surface_desugarer::desugar_surface_gift(source) {
        Ok(rep) => rep.canonical_source,
        Err(_) => source.to_owned(),
    };
    let resolved = lower_sources_to_resolved(&[SourceFile {
        path: file_name.to_owned(),
        content: canonical,
    }])
    .map_err(|diags| diags.into_iter().map(from_stage1_diag).collect::<Vec<_>>())?;
    let merged_program = merge_resolved_programs(&resolved);

    let projection = project_program(project_name, &merged_program, topology, profile)
        .map_err(|msg| vec![map_target_error(file_name, msg)])?;
    validate_target_profile_projection(file_name, profile, &projection)?;
    Ok(projection)
}

/// Fail-closed target-profile compliance gate for projected Rust 2024 artifacts:
/// - `EmbeddedNoStd` (ARM/RISC-V) and `Wasm32`: strictly forbids `main.rs`, `[[bin]]`,
///   and any `std::` / `use std` / `extern crate std` references, and requires `#![no_std]`
///   plus `default = []` in manifests.
/// - `Wasm32`: forbids legacy `#[no_mangle]` and requires `#[unsafe(no_mangle)]` +
///   `pub extern "C"` whenever a pure sync entrypoint is exported.
pub fn validate_target_profile_projection(
    primary_file: &str,
    profile: TargetProfile,
    projection: &ProgramProjection,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    if !matches!(profile, TargetProfile::EmbeddedNoStd | TargetProfile::Wasm32) {
        return Ok(());
    }

    let mut saw_lib_rs = false;
    let mut saw_wasm_unsafe_no_mangle = false;
    let mut saw_wasm_extern_c = false;

    for (path, content) in &projection.artifacts.files {
        if path == "main.rs" || path.ends_with("/main.rs") {
            return Err(vec![make_target_gate_diag(
                ERR_TARGET_NOSTD_VIOLATION,
                primary_file,
                format!("forbidden binary entrypoint `{path}` emitted for target profile `{profile:?}`"),
                "EmbeddedNoStd (ARM/RISC-V) and Wasm32 targets must emit library/cdylib targets only without main.rs",
            )]);
        }

        if path == "Cargo.toml" || path.ends_with("/Cargo.toml") {
            if content.contains("[[bin]]") {
                return Err(vec![make_target_gate_diag(
                    ERR_TARGET_NOSTD_VIOLATION,
                    primary_file,
                    format!("forbidden `[[bin]]` target found in `{path}` for `{profile:?}`"),
                    "remove [[bin]] declarations from EmbeddedNoStd and Wasm32 manifests",
                )]);
            }
            if content.contains("[features]") && !content.contains("default = []") {
                return Err(vec![make_target_gate_diag(
                    ERR_TARGET_NOSTD_VIOLATION,
                    primary_file,
                    format!("manifest `{path}` must set `default = []` (no default `std`) for `{profile:?}`"),
                    "ensure [features] sets `default = []` for EmbeddedNoStd and Wasm32 targets",
                )]);
            }
        }

        if path.ends_with(".rs") {
            if let Some(violation) = detect_forbidden_nostd_token(content, false) {
                return Err(vec![make_target_gate_diag(
                    ERR_TARGET_NOSTD_VIOLATION,
                    primary_file,
                    format!(
                        "forbidden `{violation}` reference found in `{path}` for `{profile:?}`"
                    ),
                    "replace std references with core/alloc primitives so the crate stays strictly #![no_std]",
                )]);
            }

            if path == "src/lib.rs" || path.ends_with("/src/lib.rs") {
                saw_lib_rs = true;
                if !content.contains("#![no_std]") {
                    return Err(vec![make_target_gate_diag(
                        ERR_TARGET_NOSTD_VIOLATION,
                        primary_file,
                        format!("crate root `{path}` is missing `#![no_std]` for `{profile:?}`"),
                        "emit `#![no_std]` at the top of every EmbeddedNoStd and Wasm32 crate root",
                    )]);
                }
            }

            if profile == TargetProfile::Wasm32 {
                if contains_legacy_no_mangle(content) {
                    return Err(vec![make_target_gate_diag(
                        ERR_TARGET_WASM_ABI_INVALID,
                        primary_file,
                        format!(
                            "legacy `#[no_mangle]` found in `{path}`; Rust 2024 Wasm32 boundary requires `#[unsafe(no_mangle)]`"
                        ),
                        "emit `#[unsafe(no_mangle)] pub extern \"C\"` on every Wasm32 C-ABI export",
                    )]);
                }
                if content.contains("#[unsafe(no_mangle)]") {
                    saw_wasm_unsafe_no_mangle = true;
                }
                if content.contains("pub extern \"C\"") {
                    saw_wasm_extern_c = true;
                }
            }
        }
    }

    if !saw_lib_rs {
        return Err(vec![make_target_gate_diag(
            ERR_TARGET_NOSTD_VIOLATION,
            primary_file,
            format!("no `src/lib.rs` crate root emitted for `{profile:?}`"),
            "ensure target projection emits at least one `#![no_std]` `src/lib.rs` crate root",
        )]);
    }

    if profile == TargetProfile::Wasm32
        && matches!(
            projection.artifacts.entrypoint,
            EntrypointDescriptor::PureSync { .. }
        )
        && !(saw_wasm_unsafe_no_mangle && saw_wasm_extern_c)
    {
        return Err(vec![make_target_gate_diag(
            ERR_TARGET_WASM_ABI_INVALID,
            primary_file,
            "Wasm32 entrypoint projection is missing required `#[unsafe(no_mangle)] pub extern \"C\"` boundary export"
                .to_owned(),
            "emit `#[unsafe(no_mangle)]` paired with `pub extern \"C\"` for Wasm32 C-ABI exports",
        )]);
    }

    Ok(())
}

fn finalize_multitarget_bundle(
    project_name: &str,
    primary_file: &str,
    mut check_report: SpineCheckReport,
    rust0_artifact: SpineRustArtifact,
    file_map: &BTreeMap<String, String>,
) -> Result<SpineMultiTargetBundle, Vec<UnifiedDiagnostic>> {
    // Canonical Single-Spine Semantic HIR digest verification.
    let semantic_hir: SemanticProjectIR = lower_to_semantic_hir(project_name, file_map);
    if !semantic_hir.verify_canonical_digest() {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_HIR_DIGEST_MISMATCH.to_owned(),
            stage: STAGE_6_MULTITARGET.to_owned(),
            file: primary_file.to_owned(),
            line: 1,
            col: 1,
            message: format!(
                "canonical SemanticProjectIR digest verification failed for `{project_name}`"
            ),
            derivation: vec![
                "lowered verified workspace into single_spine_hir::SemanticProjectIR".to_owned(),
                "FNV-1a64 canonical digest self-check did not match".to_owned(),
            ],
            witness: Some(semantic_hir.canonical_digest),
            fix_hint: "ensure all input modules contain deterministic, well-formed Gift v1.0 items"
                .to_owned(),
        }]);
    }

    // Wasm (`wasm32-wasip2` WIT + Zero-WASI 5-cap policy) and Embedded `#![no_std]` (`PTR=4`).
    let targets: MultiTargetArtifacts = emit_multi_target_artifacts(project_name, file_map)
        .map_err(|msg| vec![map_target_error(primary_file, msg)])?;

    if targets.ptr4_stack_bytes > MAX_PTR4_STACK_BYTES {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_MEM_STACK_EXCEEDED.to_owned(),
            stage: STAGE_6_MULTITARGET.to_owned(),
            file: primary_file.to_owned(),
            line: 1,
            col: 1,
            message: format!(
                "PTR=4 static stack usage ({} bytes) exceeds 16 KiB embedded budget ({MAX_PTR4_STACK_BYTES} bytes)",
                targets.ptr4_stack_bytes
            ),
            derivation: vec![
                "computed conservative PTR=4 worst-case call-graph stack frame".to_owned(),
                format!(
                    "observed {} bytes > limit {MAX_PTR4_STACK_BYTES} bytes",
                    targets.ptr4_stack_bytes
                ),
            ],
            witness: Some(format!("ptr4_stack_bytes={}", targets.ptr4_stack_bytes)),
            fix_hint: "reduce state/record size or split heavy helpers out of core_m0".to_owned(),
        }]);
    }

    validate_wasm_policy_json(primary_file, &targets.wasm_policy_json)?;
    validate_embedded_no_std_source(primary_file, &targets.embedded_no_std_rs)?;

    // Synchronized Polyglot SDK contracts (OpenAPI 3.1, Protobuf v3, TypeScript, Python).
    let polyglot: PolyglotBundle = generate_polyglot_contracts(project_name, file_map);

    if !check_report
        .stages_passed
        .iter()
        .any(|stage| stage == STAGE_6_MULTITARGET)
    {
        check_report
            .stages_passed
            .push(STAGE_6_MULTITARGET.to_owned());
    }

    Ok(SpineMultiTargetBundle {
        check_report,
        rust0_artifact,
        wasm_wit: targets.wasm_wit,
        no_std_rs: targets.embedded_no_std_rs,
        max_stack_bytes_ptr4: targets.ptr4_stack_bytes,
        openapi_json: polyglot.openapi_3_1_json,
        protobuf_proto: polyglot.protobuf_v3,
        typescript_dts: polyglot.typescript_dts,
        python_pyi: polyglot.python_typed_py,
    })
}

fn validate_embedded_no_std_source(
    primary_file: &str,
    no_std_rs: &str,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    if !no_std_rs.starts_with("#![no_std]") || !no_std_rs.contains("#![forbid(unsafe_code)]") {
        return Err(vec![make_target_gate_diag(
            ERR_TARGET_NOSTD_VIOLATION,
            primary_file,
            "emitted embedded module must begin with `#![no_std]` and enforce `#![forbid(unsafe_code)]`"
                .to_owned(),
            "ensure embedded ARM/RISC-V codegen emits `#![no_std]` and `#![forbid(unsafe_code)]` headers",
        )]);
    }
    if let Some(violation) = detect_forbidden_nostd_token(no_std_rs, true) {
        return Err(vec![make_target_gate_diag(
            ERR_TARGET_NOSTD_VIOLATION,
            primary_file,
            format!("emitted embedded `#![no_std]` module contains forbidden `{violation}`"),
            "remove std references and binary `fn main` entrypoints from EmbeddedNoStd output",
        )]);
    }
    Ok(())
}

fn detect_forbidden_nostd_token(source: &str, forbid_fn_main: bool) -> Option<&'static str> {
    for raw_line in source.lines() {
        let code = raw_line.split("//").next().unwrap_or("");
        if code.contains("std::") {
            return Some("std::");
        }
        if code.contains("use std ") || code.contains("use std;") || code.contains("use ::std") {
            return Some("use std");
        }
        if code.contains("extern crate std") {
            return Some("extern crate std");
        }
        if forbid_fn_main && code.contains("fn main(") {
            return Some("fn main(");
        }
    }
    None
}

fn contains_legacy_no_mangle(source: &str) -> bool {
    source.lines().any(|raw_line| {
        let code = raw_line.split("//").next().unwrap_or("");
        code.contains("#[no_mangle]")
    })
}

fn make_target_gate_diag(
    code: &str,
    primary_file: &str,
    message: String,
    fix_hint: &str,
) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: code.to_owned(),
        stage: STAGE_6_MULTITARGET.to_owned(),
        file: primary_file.to_owned(),
        line: 1,
        col: 1,
        message,
        derivation: vec!["Stage 6 multi-target compliance gate failed".to_owned()],
        witness: None,
        fix_hint: fix_hint.to_owned(),
    }
}

fn validate_wasm_policy_json(
    primary_file: &str,
    policy_json: &str,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    if policy_json.trim().is_empty()
        || !policy_json.contains("\"zero_wasi_default_deny\": true")
        || !policy_json.contains("\"wasm32-wasip2\"")
    {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_TARGET_POLICY_INVALID.to_owned(),
            stage: STAGE_6_MULTITARGET.to_owned(),
            file: primary_file.to_owned(),
            line: 1,
            col: 1,
            message: "emitted Zero-WASI capability policy failed default-deny integrity check"
                .to_owned(),
            derivation: vec![
                "inspected emitted wasm32-wasip2 capability policy JSON".to_owned(),
                "required zero_wasi_default_deny=true marker was absent".to_owned(),
            ],
            witness: None,
            fix_hint: "verify wasm_no_std_targets capability policy generation".to_owned(),
        }]);
    }
    Ok(())
}

fn merge_resolved_programs(resolved: &crate::spine_stage1_cst_hir::ResolvedWorkspace) -> Program {
    let mut merged = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };

    let mut seen_records: BTreeSet<String> = BTreeSet::new();
    let mut seen_enums: BTreeSet<String> = BTreeSet::new();
    let mut seen_specs: BTreeSet<String> = BTreeSet::new();
    let mut seen_effects: BTreeSet<String> = BTreeSet::new();
    let mut seen_designs: BTreeSet<String> = BTreeSet::new();
    let mut seen_functions: BTreeSet<String> = BTreeSet::new();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };
        if merged.module.is_none() {
            merged.module = unit.program.module.clone();
        }
        merged.uses.extend(unit.program.uses.iter().cloned());

        for rec in &unit.program.records {
            if seen_records.insert(rec.name.clone()) {
                merged.records.push(rec.clone());
            }
        }
        for en in &unit.program.enums {
            if seen_enums.insert(en.name.clone()) {
                merged.enums.push(en.clone());
            }
        }
        for spec in &unit.program.specs {
            if seen_specs.insert(spec.name.clone()) {
                merged.specs.push(spec.clone());
            }
        }
        for eff in &unit.program.effects {
            if seen_effects.insert(eff.name.clone()) {
                merged.effects.push(eff.clone());
            }
        }
        for design in &unit.program.designs {
            if seen_designs.insert(design.name.clone()) {
                merged.designs.push(design.clone());
            }
        }
        for func in &unit.program.functions {
            if seen_functions.insert(func.name.clone()) {
                merged.functions.push(func.clone());
            }
        }
    }

    merged
}

fn from_stage1_diag(diag: SpineDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: diag.code,
        stage: STAGE_1_2.to_owned(),
        file: diag.file,
        line: diag.line.max(1),
        col: diag.col.max(1),
        message: diag.message,
        derivation: diag.derivation,
        witness: diag.witness,
        fix_hint: diag.fix_hint,
    }
}

fn map_target_error(file_name: &str, message: String) -> UnifiedDiagnostic {
    let (code, fix_hint) = if message.starts_with(ERR_MEM_STACK_EXCEEDED) {
        (
            ERR_MEM_STACK_EXCEEDED,
            "reduce state/record size so PTR=4 worst-case stack stays within 16 KiB",
        )
    } else if message.starts_with(ERR_MEM_STACK_CYCLE) {
        (
            ERR_MEM_STACK_CYCLE,
            "eliminate direct or mutual recursion in core_m0 functions",
        )
    } else if message.starts_with(ERR_TARGET_INVALID_PROJECT) {
        (
            ERR_TARGET_INVALID_PROJECT,
            "pass a project_name containing at least one ASCII alphanumeric character",
        )
    } else if message.starts_with(ERR_TARGET_EMPTY_FILES) {
        (
            ERR_TARGET_EMPTY_FILES,
            "supply at least one .gift source file",
        )
    } else if message.starts_with(ERR_SYN_NO_AT_ATTR) {
        (
            ERR_SYN_NO_AT_ATTR,
            "remove forbidden `@` attributes; use Gift v1.0 keyword syntax instead",
        )
    } else {
        (
            ERR_E_TARGET_EMIT_FAILED,
            "inspect design states, transitions, and function signatures for target compatibility",
        )
    };

    UnifiedDiagnostic {
        code: code.to_owned(),
        stage: STAGE_6_MULTITARGET.to_owned(),
        file: file_name.to_owned(),
        line: 1,
        col: 1,
        message,
        derivation: vec![
            "Stage 1-6A passed; Stage 6 multi-target lowering rejected input".to_owned(),
        ],
        witness: None,
        fix_hint: fix_hint.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VAULT_GIFT: &str = r#"
module demo.vault;

fn add_fee(amount: Int, fee: Int) -> Int {
    amount +? fee
}

design Vault {
    state from_bal: Int = 100;
    state to_bal: Int = 0;
    on Transfer(amt: Int) when from_bal >= amt {
        from_bal = from_bal -? amt;
        to_bal = to_bal +? amt;
    }
    spec conserves from_bal + to_bal;
}
"#;

    const SAMPLE_PURE_ENTRY_GIFT: &str = r#"
module demo.entry;

pub fn main() -> Int {
    42
}
"#;

    #[test]
    fn emits_all_targets_for_valid_program_with_design_and_fn() {
        let bundle = emit_spine_multitarget_bundle("vault_core", "vault.gift", SAMPLE_VAULT_GIFT)
            .expect("valid .gift program with design and fn must emit all targets");

        // 1. Check report & Stage 6A native Rust 2024 crate.
        assert_eq!(bundle.check_report.module_count, 1);
        assert_eq!(bundle.check_report.wall2_designs_verified, 1);
        assert!(bundle.check_report.diagnostics.is_empty());
        assert!(
            bundle
                .check_report
                .stages_passed
                .iter()
                .any(|s| s == STAGE_6_MULTITARGET)
        );
        assert!(
            bundle
                .rust0_artifact
                .cargo_toml
                .contains("edition = \"2024\"")
        );
        assert!(
            bundle
                .rust0_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );
        assert!(bundle.rust0_artifact.lib_rs.contains("pub fn add_fee"));
        assert!(bundle.rust0_artifact.lib_rs.contains("Vault"));

        // 2. Wasm (`wasm32-wasip2`) Component Model WIT world + capability policy.
        assert!(bundle.wasm_wit.contains("package gift:vault-core@1.0.0;"));
        assert!(bundle.wasm_wit.contains("world vault-core-edge"));
        assert!(bundle.wasm_wit.contains("interface core-engine"));

        let policy_json =
            emit_spine_wasm_policy_json("vault_core", "vault.gift", SAMPLE_VAULT_GIFT)
                .expect("policy JSON must emit for valid program");
        assert!(policy_json.contains("\"target\": \"wasm32-wasip2\""));
        assert!(policy_json.contains("\"zero_wasi_default_deny\": true"));

        // 3. Embedded `#![no_std]` (`PTR=4`, `<= 16 KiB` static stack budget).
        assert!(bundle.max_stack_bytes_ptr4 > 0);
        assert!(bundle.max_stack_bytes_ptr4 <= MAX_PTR4_STACK_BYTES);
        assert!(bundle.no_std_rs.contains("VaultState"));

        // 4. Polyglot contracts (OpenAPI 3.1, Protobuf v3, TypeScript `.d.ts`, Python stub).
        assert!(bundle.openapi_json.contains("\"openapi\": \"3.1.0\""));
        assert!(bundle.openapi_json.contains("Vault"));
        assert!(bundle.protobuf_proto.contains("syntax = \"proto3\";"));
        assert!(bundle.protobuf_proto.contains("Vault"));
        assert!(bundle.typescript_dts.contains("Vault"));
        assert!(
            bundle.typescript_dts.contains("addFee") || bundle.typescript_dts.contains("add_fee")
        );
        assert!(bundle.python_pyi.contains("Vault"));
        assert!(bundle.python_pyi.contains("add_fee"));
    }

    #[test]
    fn emission_is_strictly_deterministic_and_byte_identical() {
        let first = emit_spine_multitarget_bundle("vault_core", "vault.gift", SAMPLE_VAULT_GIFT)
            .expect("first emission must succeed");
        let second = emit_spine_multitarget_bundle("vault_core", "vault.gift", SAMPLE_VAULT_GIFT)
            .expect("second emission must succeed");

        assert_eq!(first, second);
        assert_eq!(
            first.rust0_artifact.cargo_toml.as_bytes(),
            second.rust0_artifact.cargo_toml.as_bytes()
        );
        assert_eq!(
            first.rust0_artifact.lib_rs.as_bytes(),
            second.rust0_artifact.lib_rs.as_bytes()
        );
        assert_eq!(first.wasm_wit.as_bytes(), second.wasm_wit.as_bytes());
        assert_eq!(first.no_std_rs.as_bytes(), second.no_std_rs.as_bytes());
        assert_eq!(first.max_stack_bytes_ptr4, second.max_stack_bytes_ptr4);
        assert_eq!(
            first.openapi_json.as_bytes(),
            second.openapi_json.as_bytes()
        );
        assert_eq!(
            first.protobuf_proto.as_bytes(),
            second.protobuf_proto.as_bytes()
        );
        assert_eq!(
            first.typescript_dts.as_bytes(),
            second.typescript_dts.as_bytes()
        );
        assert_eq!(first.python_pyi.as_bytes(), second.python_pyi.as_bytes());
    }

    #[test]
    fn embedded_and_native_outputs_carry_no_std_and_forbid_unsafe_headers() {
        let bundle = emit_spine_multitarget_bundle("vault_core", "vault.gift", SAMPLE_VAULT_GIFT)
            .expect("emission must succeed");

        assert!(
            bundle
                .no_std_rs
                .starts_with("#![no_std]\n#![forbid(unsafe_code)]")
        );
        assert!(
            bundle
                .no_std_rs
                .contains("const _: () = assert!(ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES);")
        );
        assert!(
            bundle
                .rust0_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );
    }

    #[test]
    fn rejects_invalid_gift_with_proof_level_diagnostics() {
        // 1. Forbidden `@` attribute rejected at Stage 1-2 with proof-level diagnostic.
        let bad_attr = "@pure fn f() -> Int { 1 }";
        let attr_diags = emit_spine_multitarget_bundle("bad_attr", "bad_attr.gift", bad_attr)
            .expect_err("forbidden `@` attribute must be rejected");
        assert!(!attr_diags.is_empty());
        let rendered_attr = attr_diags[0].render_human();
        assert!(rendered_attr.contains("error["));
        assert!(rendered_attr.contains("bad_attr.gift"));

        // 2. Weak guard violating non-negativity rejected at Stage 5 with counterexample witness.
        let weak_design = r#"
            design WeakVault {
                state from_bal: Int = 100;
                state to_bal: Int = 0;
                on Transfer(amt: Int) when amt >= 0 {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }
                spec conserves from_bal + to_bal;
            }
        "#;
        let verify_diags =
            emit_spine_multitarget_bundle("weak_vault", "weak_vault.gift", weak_design)
                .expect_err("leaking/negative-balance design must fail Stage 5 verification");
        assert!(
            verify_diags
                .iter()
                .any(|d| d.code == ERR_E_VER_NONNEG_VIOLATED && d.witness.is_some())
        );
        let rendered_verify = verify_diags[0].render_human();
        assert!(rendered_verify.contains("witness/counterexample:"));
    }

    #[test]
    fn emits_multitarget_bundle_for_multifile_workspace() {
        let files = vec![
            SourceFile {
                path: "math.gift".to_owned(),
                content: r#"
                    module demo.math;
                    pub fn add_bonus(a: Int, b: Int) -> Int {
                        a +? b
                    }
                "#
                .to_owned(),
            },
            SourceFile {
                path: "vault.gift".to_owned(),
                content: r#"
                    module demo.vault;
                    design Vault {
                        state from_bal: Int = 100;
                        state to_bal: Int = 0;
                        on Transfer(amt: Int) when from_bal >= amt {
                            from_bal = from_bal -? amt;
                            to_bal = to_bal +? amt;
                        }
                        spec conserves from_bal + to_bal;
                    }
                "#
                .to_owned(),
            },
        ];

        let bundle = emit_spine_multitarget_workspace("demo_ws", &files)
            .expect("valid multi-file workspace must emit all targets");
        assert_eq!(bundle.check_report.module_count, 2);
        assert_eq!(bundle.check_report.wall2_designs_verified, 1);
        assert!(bundle.rust0_artifact.lib_rs.contains("pub fn add_bonus"));
        assert!(bundle.rust0_artifact.lib_rs.contains("Vault"));
        assert!(
            bundle
                .no_std_rs
                .starts_with("#![no_std]\n#![forbid(unsafe_code)]")
        );
        assert!(bundle.max_stack_bytes_ptr4 <= MAX_PTR4_STACK_BYTES);
    }

    #[test]
    fn embedded_nostd_and_wasm32_profiles_forbid_main_rs_std_and_enforce_wasm_c_abi() {
        // 1. EmbeddedNoStd (ARM Cortex-M / RISC-V): no main.rs, no [[bin]], no std::, strict #![no_std].
        let embedded = emit_spine_target_profile_artifacts(
            "demo_entry",
            "entry.gift",
            SAMPLE_PURE_ENTRY_GIFT,
            ProjectionTopology::SingleCrateMultiMod,
            TargetProfile::EmbeddedNoStd,
        )
        .expect("EmbeddedNoStd projection must pass strict no_std gate");
        assert!(
            !embedded
                .artifacts
                .files
                .keys()
                .any(|p| p == "main.rs" || p.ends_with("/main.rs"))
        );
        for (path, body) in &embedded.artifacts.files {
            if path.ends_with(".rs") {
                assert!(
                    detect_forbidden_nostd_token(body, false).is_none(),
                    "EmbeddedNoStd file `{path}` must not reference std"
                );
            }
        }

        // 2. Wasm32: no main.rs, no std::, strict #![no_std], and #[unsafe(no_mangle)] pub extern "C".
        let wasm = emit_spine_target_profile_artifacts(
            "demo_entry",
            "entry.gift",
            SAMPLE_PURE_ENTRY_GIFT,
            ProjectionTopology::SingleCrateMultiMod,
            TargetProfile::Wasm32,
        )
        .expect("Wasm32 projection must pass strict no_std and C-ABI boundary gates");
        assert!(
            !wasm
                .artifacts
                .files
                .keys()
                .any(|p| p == "main.rs" || p.ends_with("/main.rs"))
        );
        let has_wasm_export = wasm.artifacts.files.values().any(|body| {
            body.contains("#[unsafe(no_mangle)]") && body.contains("pub extern \"C\"")
        });
        assert!(
            has_wasm_export,
            "Wasm32 projection must expose #[unsafe(no_mangle)] pub extern \"C\" boundary"
        );
    }

    #[test]
    fn target_profile_gate_rejects_injected_main_rs_std_ref_and_legacy_no_mangle() {
        // Embedded source containing std:: or fn main() fails closed.
        let bad_std_src = "#![no_std]\n#![forbid(unsafe_code)]\npub fn f() { let _ = std::vec::Vec::<u8>::new(); }\n";
        let std_diags = validate_embedded_no_std_source("bad.gift", bad_std_src)
            .expect_err("std:: reference in embedded output must fail closed");
        assert_eq!(std_diags[0].code, ERR_TARGET_NOSTD_VIOLATION);

        let bad_main_src = "#![no_std]\n#![forbid(unsafe_code)]\nfn main() {}\n";
        let main_diags = validate_embedded_no_std_source("bad.gift", bad_main_src)
            .expect_err("fn main() in embedded output must fail closed");
        assert_eq!(main_diags[0].code, ERR_TARGET_NOSTD_VIOLATION);

        // Projected Wasm32 artifact with injected src/main.rs fails closed.
        let mut tampered_main = emit_spine_target_profile_artifacts(
            "demo_entry",
            "entry.gift",
            SAMPLE_PURE_ENTRY_GIFT,
            ProjectionTopology::SingleCrateMultiMod,
            TargetProfile::Wasm32,
        )
        .expect("baseline Wasm32 projection must succeed");
        tampered_main
            .artifacts
            .files
            .insert("src/main.rs".to_owned(), "fn main() {}\n".to_owned());
        let main_err =
            validate_target_profile_projection("entry.gift", TargetProfile::Wasm32, &tampered_main)
                .expect_err("src/main.rs must be rejected on Wasm32");
        assert_eq!(main_err[0].code, ERR_TARGET_NOSTD_VIOLATION);

        // Projected Wasm32 artifact with legacy #[no_mangle] fails closed.
        let mut tampered_abi = emit_spine_target_profile_artifacts(
            "demo_entry",
            "entry.gift",
            SAMPLE_PURE_ENTRY_GIFT,
            ProjectionTopology::SingleCrateMultiMod,
            TargetProfile::Wasm32,
        )
        .expect("baseline Wasm32 projection must succeed");
        for body in tampered_abi.artifacts.files.values_mut() {
            if body.contains("#[unsafe(no_mangle)]") {
                *body = body.replace("#[unsafe(no_mangle)]", "#[no_mangle]");
            }
        }
        let abi_err =
            validate_target_profile_projection("entry.gift", TargetProfile::Wasm32, &tampered_abi)
                .expect_err("legacy #[no_mangle] must be rejected on Wasm32");
        assert_eq!(abi_err[0].code, ERR_TARGET_WASM_ABI_INVALID);
    }
}
