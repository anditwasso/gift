//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Multi-File `.gift` Workspace Cross-Module Compiler, Whole-Program Merger,
//! Function Inliner, Cross-Module `design` Wall 2 + Multi-Seed DST Verifier,
//! and Bit-Exact Rust-0 vs `gift-vm` Execution Spine.
//!
//! Orchestrates multi-file `.gift` workspaces end-to-end through the 6-Stage
//! Single-Spine Compiler:
//!
//!   Stage 0: Zero-loss surface ergonomics desugaring (`surface_desugarer::desugar_surface_gift`)
//!
//!   Stage 1-2: Lossless CST recovery, Pratt parsing, visibility lattice check, and
//!    acyclic topological DAG resolution (`spine_stage1_cst_hir::lower_sources_to_resolved`)
//!
//!   Whole-Program Merge: Deterministic topological merge of exported types (records,
//!    enums), effects, designs, specs, and functions into a unified `crate::Program`
//!
//!   Stages 3-5: Whole-program THIR type/effect checking (`spine_stage3_thir`),
//!    MIR/SSA optimization + CFG ownership + Maranget pattern exhaustiveness
//!    (`spine_stage4_mir`), and Wall 2 `GFC1` formal verification (`spine_stage5_verify`)
//!
//!   Stage 6A: Single whole-program `#![forbid(unsafe_code)]` Rust 2024 crate emission
//!    (`spine_stage6_rust0::emit_program_rust0`) with `step_in_place` engines for `design`s
//!
//!   Stage 6B: Whole-program deterministic `gift-vm` execution with cross-module helper
//!    inlining and exact `wcf_upper` fuel bounds (`spine_stage6_vm::run_program_on_vm`)
//!
//!   Cross-Module `design` DST: Deterministic multi-seed `SplitMix64` simulation over
//!    all Wall 2 certified `DesignDecl` state machines across the workspace
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing modules in `gift-v1-frontend`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Rust 2024 edition compliant

const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::path::Path;

use crate::Program;
use crate::diagnostic_catalog_ssot::{
    ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN, ERR_E_PKG_CYCLIC_DEPENDENCY, ERR_E_PKG_DIAMOND_CONFLICT,
    ERR_E_VER_WALL2_REJECTED,
};

const ERR_E_CGN_RUST0_EMIT: &str = "E-CGN-RUST0-EMIT";
const ERR_E_DST_LOWER_FAILED: &str = "E-DST-LOWER-FAILED";
const ERR_E_PKG_WORKSPACE_LOAD: &str = "E-PKG-WORKSPACE-LOAD";
const ERR_E_VM_EXEC_FAILED: &str = "E-VM-EXEC-FAILED";
use crate::real_design_dst::run_single_design_dst;
use crate::spine_design_dst_verifier::{
    DEFAULT_DST_INITIAL_SEED, STAGE_DESIGN_DST, lower_design_decl_to_dst,
};
use crate::spine_driver::{
    STAGE_1_2, STAGE_5, STAGE_6_RUST0, STAGE_6_VM, SpineCheckReport, UnifiedDiagnostic,
};
use crate::spine_stage1_cst_hir::SourceFile;
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_stage6_vm::{SpineVmRun, run_program_on_vm};
use crate::test_dst_runner::{DstConfig, DstSuiteReport, TestCaseResult};
use crate::vm_full_compiler::VmVal;
use crate::workspace_builder::discover_workspace_from_manifest_dir;

#[cfg(test)]
use crate::spine_driver::{STAGE_3, STAGE_4};
#[cfg(test)]
use std::collections::BTreeSet;

mod diag_adapters;
mod generic_prelinker;
mod pipeline;
mod prevalidation;
mod ws_lexer;

pub use generic_prelinker::propagate_cross_module_generics;

use pipeline::prepare_checked_workspace;

/// Canonical error code emitted when a workspace contains zero source files.
pub const ERR_PKG_EMPTY_WORKSPACE: &str = "E-PKG-EMPTY-WORKSPACE";

/// Canonical error code emitted when two modules declare colliding top-level symbols
/// during whole-program workspace merging.
pub const ERR_PKG_SYMBOL_COLLISION: &str = "E-PKG-SYMBOL-COLLISION";

/// Canonical error code emitted when two modules declare duplicate `design` state
/// machine names during whole-program workspace merging.
pub const ERR_MOD_DUPLICATE_DESIGN: &str = "E-MOD-DUPLICATE-DESIGN";

/// Unified output of compiling a multi-file `.gift` workspace through all 6 stages
/// into a merged whole-program AST and a Rust 2024 crate artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCompileOutput {
    pub topo_order: Vec<String>,
    pub merged_program: Program,
    pub check_report: SpineCheckReport,
    pub rust_artifact: SpineRustArtifact,
}

/// Combined cross-module Wall 2 certification, multi-seed DST simulation, and
/// optional `gift-vm` execution report for a multi-file `.gift` workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceDesignDstReport {
    pub topo_order: Vec<String>,
    pub wall2_designs_verified: usize,
    pub designs_simulated: usize,
    pub seeds_per_design: u64,
    pub total_transitions_executed: u64,
    pub all_invariants_held: bool,
    pub vm_entry_result: Option<VmVal>,
}

// ============================================================================
// Public Workspace Compilation, DST Verification & Execution Entry Points
// ============================================================================

/// Compiles a multi-file `.gift` workspace through the complete 6-stage single-spine
/// pipeline:
///
///   Desugars each file via [`desugar_surface_gift`],
///
///   Resolves topological build order and cross-module visibility via
///    [`lower_sources_to_resolved`],
///
///   Merges exported types (records, enums), effects, designs, specs, and functions
///    across all modules in topological order into a unified whole-program [`Program`],
///
///   Runs full whole-program Stages 3-5 checking (THIR, MIR/CFG/Maranget, Wall 2) and
///    emits a single whole-program Rust 2024 crate via [`emit_program_rust0`].
pub fn compile_workspace_spine(
    crate_name: &str,
    files: &[SourceFile],
) -> Result<WorkspaceCompileOutput, Vec<UnifiedDiagnostic>> {
    let (topo_order, merged_program, mut check_report, root_file) =
        prepare_checked_workspace(files)?;

    let rust_artifact = emit_program_rust0(crate_name, &merged_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_E_CGN_RUST0_EMIT.to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: root_file.clone(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!(
                "Stage 6A whole-program Rust-0 emission for workspace crate `{crate_name}`"
            )],
            witness: None,
            fix_hint: "Check merged record/enum/function signatures for Rust 2024 compatibility."
                .to_string(),
        }]
    })?;

    check_report.stages_passed.push(STAGE_6_RUST0.to_string());

    Ok(WorkspaceCompileOutput {
        topo_order,
        merged_program,
        check_report,
        rust_artifact,
    })
}

/// Compiles a multi-file `.gift` workspace containing cross-module generic
/// functions and generic records through the complete 6-stage single-spine
/// pipeline, automatically propagating generic templates across module boundaries,
/// deduplicating identical specializations, and pruning uncalled default fallbacks.
pub fn compile_cross_module_generic_workspace(
    crate_name: &str,
    files: &[SourceFile],
) -> Result<WorkspaceCompileOutput, Vec<UnifiedDiagnostic>> {
    compile_workspace_spine(crate_name, files)
}

fn manifest_discovery_err_to_diag(dir: &Path, msg: String) -> Vec<UnifiedDiagnostic> {
    let code = if msg.contains(ERR_E_PKG_CYCLIC_DEPENDENCY) {
        ERR_E_PKG_CYCLIC_DEPENDENCY
    } else if msg.contains(ERR_E_PKG_DIAMOND_CONFLICT) {
        ERR_E_PKG_DIAMOND_CONFLICT
    } else if msg.contains(ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN) {
        ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN
    } else {
        ERR_E_PKG_WORKSPACE_LOAD
    };
    vec![UnifiedDiagnostic {
        code: code.to_string(),
        stage: STAGE_1_2.to_string(),
        file: dir.join(MANIFEST_GIFT_TOML).display().to_string(),
        line: 1,
        col: 1,
        message: msg,
        derivation: vec![format!(
            "Multi-file workspace manifest discovery at `{}`",
            dir.display()
        )],
        witness: None,
        fix_hint:
            "Check `gift.toml` workspace members, dependency versions, and `src/*.gift` modules."
                .to_string(),
    }]
}

fn sanitize_workspace_crate_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '_' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "gift_workspace".to_string()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("gift_{trimmed}")
    }
}

/// Discovers a multi-file Gift workspace from `dir` (directory containing `gift.toml`,
/// or a direct `gift.toml` path), enforces package-graph acyclicity
/// (`E-PKG-CYCLIC-DEPENDENCY`), diamond dependency coherence (`E-PKG-DIAMOND-CONFLICT`),
/// explicit non-wildcard imports (`E-MOD-WILDCARD-IMPORT-FORBIDDEN`), and visibility
/// non-escape (`E-VIS-ESCAPE`), and compiles the full workspace through all 6 stages
/// of the single-spine compiler.
pub fn compile_workspace_from_manifest_dir(
    dir: &Path,
) -> Result<WorkspaceCompileOutput, Vec<UnifiedDiagnostic>> {
    let discovered = discover_workspace_from_manifest_dir(dir)
        .map_err(|msg| manifest_discovery_err_to_diag(dir, msg))?;
    let crate_name = sanitize_workspace_crate_ident(&discovered.package_name);
    compile_workspace_spine(&crate_name, &discovered.source_files)
}

/// Discovers a multi-file Gift workspace from `dir` (`gift.toml` directory or file)
/// and executes `entry_fn` on `gift-vm` through the single-spine workspace pipeline.
pub fn run_workspace_from_manifest_dir_on_vm(
    dir: &Path,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let discovered = discover_workspace_from_manifest_dir(dir)
        .map_err(|msg| manifest_discovery_err_to_diag(dir, msg))?;
    run_workspace_on_vm(&discovered.source_files, entry_fn)
}

/// Compiles a multi-file `.gift` workspace through Stages 0-5, merges all modules in
/// topological order, and executes `entry_fn` on `gift-vm` with cross-module helper
/// function inlining and exact static `wcf_upper` fuel bounds.
pub fn run_workspace_on_vm(
    files: &[SourceFile],
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let (_topo_order, merged_program, _check_report, root_file) = prepare_checked_workspace(files)?;

    run_program_on_vm(&merged_program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_E_VM_EXEC_FAILED.to_string(),
            stage: STAGE_6_VM.to_string(),
            file: root_file,
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!(
                "Stage 6B whole-program VM execution of entry function `{entry_fn}`"
            )],
            witness: None,
            fix_hint: "Verify entry function name, 0-parameter pure signature, and checked arithmetic bounds."
                .to_string(),
        }]
    })
}

/// Compiles a multi-file `.gift` workspace via [`compile_workspace_spine`],
/// verifies that every merged `DesignDecl` passed Stage 5 Wall 2 `GFC1` static
/// conservation/invariant certification and emitted a Rust-0 `step_in_place`
/// engine, executes deterministic multi-seed `SplitMix64` DST simulation across
/// `seeds * steps_per_seed` transitions per design, and optionally runs
/// `optional_entry_fn` on `gift-vm`.
pub fn verify_and_simulate_workspace_designs(
    crate_name: &str,
    files: &[SourceFile],
    seeds: u64,
    steps_per_seed: u64,
    optional_entry_fn: Option<&str>,
) -> Result<WorkspaceDesignDstReport, Vec<UnifiedDiagnostic>> {
    // 1. Compile the multi-file workspace through all 6 stages (including Stage 5 Wall 2).
    let compiled = compile_workspace_spine(crate_name, files)?;

    let design_count = compiled.merged_program.designs.len();
    let wall2_designs_verified = compiled.check_report.wall2_designs_verified;

    // 2. Confirm every merged `DesignDecl` passed Stage 5 Wall 2 GFC1 certification.
    if wall2_designs_verified != design_count {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            stage: STAGE_5.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: format!(
                "workspace Wall 2 verification mismatch: verified {wall2_designs_verified} of {design_count} merged designs"
            ),
            derivation: vec![
                "Cross-module workspace DST requires every merged `design` to hold a Stage 5 Wall 2 GFC1 certificate"
                    .to_string(),
            ],
            witness: Some(format!(
                "wall2_designs_verified={wall2_designs_verified}, expected={design_count}"
            )),
            fix_hint: "Ensure every `design` state machine in the workspace satisfies all Wall 2 conservation and non-negativity obligations."
                .to_string(),
        }]);
    }

    // 3. Confirm Stage 6A Rust-0 emission generated `step_in_place` engines for designs.
    if design_count > 0 && !compiled.rust_artifact.lib_rs.contains("step_in_place") {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_E_CGN_RUST0_EMIT.to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: format!(
                "emitted Rust-0 workspace crate `{crate_name}` is missing `step_in_place` engine code for {design_count} design(s)"
            ),
            derivation: vec![format!(
                "Stage 6A Rust-0 emission verification for workspace crate `{crate_name}`"
            )],
            witness: None,
            fix_hint: "Inspect `emit_program_rust0` lowering for workspace `design` declarations."
                .to_string(),
        }]);
    }

    // 4. Lower every merged `DesignDecl` into `real_design_dst::ParsedDesign`.
    let mut lowered_designs = Vec::with_capacity(design_count);
    for design in &compiled.merged_program.designs {
        let parsed = lower_design_decl_to_dst(design).map_err(|reason| {
            vec![UnifiedDiagnostic {
                code: ERR_E_DST_LOWER_FAILED.to_string(),
                stage: STAGE_DESIGN_DST.to_string(),
                file: "<workspace>".to_string(),
                line: design.span.line.max(1),
                col: design.span.col.max(1),
                message: format!("[design `{}`] {reason}", design.name),
                derivation: vec![format!(
                    "Lowering merged workspace design `{}` into real_design_dst",
                    design.name
                )],
                witness: None,
                fix_hint: "Use supported arithmetic, comparison, and boolean expressions in design guards, updates, and specs."
                    .to_string(),
            }]
        })?;
        lowered_designs.push(parsed);
    }

    // 5. Execute deterministic multi-seed SplitMix64 simulation across all designs.
    let cfg = DstConfig {
        initial_seed: DEFAULT_DST_INITIAL_SEED,
        num_seeds: usize::try_from(seeds).unwrap_or(usize::MAX),
        steps_per_seed: usize::try_from(steps_per_seed).unwrap_or(usize::MAX),
        fault_rate_bps: 0,
    };

    let mut results: Vec<TestCaseResult> = Vec::with_capacity(lowered_designs.len());
    let mut total_transitions_executed: u64 = 0;

    for parsed in &lowered_designs {
        let res = run_single_design_dst(parsed, &cfg);
        let executed = (res.seeds_run as u64).saturating_mul(steps_per_seed);
        total_transitions_executed = total_transitions_executed.saturating_add(executed);
        results.push(res);
    }

    let suite_report = DstSuiteReport::from_results(results);
    let all_invariants_held = suite_report.all_passed();

    // 6. Optionally execute the workspace entry function on `gift-vm`.
    let vm_entry_result = match optional_entry_fn {
        Some(entry) => Some(run_workspace_on_vm(files, entry)?.value),
        None => None,
    };

    Ok(WorkspaceDesignDstReport {
        topo_order: compiled.topo_order,
        wall2_designs_verified,
        designs_simulated: lowered_designs.len(),
        seeds_per_design: seeds,
        total_transitions_executed,
        all_invariants_held,
        vm_entry_result,
    })
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "../workspace_support/tests/workspace_compiler_tests.rs"]
mod workspace_compiler_tests;

#[cfg(test)]
mod tests;
