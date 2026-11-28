// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Core 6-stage single-spine check, build, and VM run orchestration.

const ERR_E_CGN_EMPTY_PROGRAM: &str = "E-CGN-EMPTY-PROGRAM";
const ERR_E_CGN_RUST0_EMIT: &str = "E-CGN-RUST0-EMIT";
const ERR_E_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";
const ERR_E_VM_EMPTY_PROGRAM: &str = "E-VM-EMPTY-PROGRAM";
const ERR_E_VM_EXEC_FAILED: &str = "E-VM-EXEC-FAILED";

use super::diagnostics::{
    from_stage1, from_stage3, from_stage4, from_stage5, is_direct_stage0_error,
    is_stage0_lexer_error, parse_desugar_diagnostic,
};
use super::mir_opt::{
    apply_mir_optimizations_with_config, derive_proof_erasure_if_enabled, summarize_proof_erasure,
    verify_program_stack_budget,
};
use super::{
    CompiledUnit, STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, STAGE_6_RUST0, STAGE_6_VM,
    SpineBuildOutput, SpineCheckReport, SpinePipelineConfig, UnifiedDiagnostic,
};
use crate::Program;
use crate::spine_stage1_cst_hir::{SourceFile, lower_sources_to_resolved};
use crate::spine_stage3_thir::check_program_to_thir;
use crate::spine_stage4_mir::lower_and_optimize_mir;
use crate::spine_stage5_verify::verify_program_spine;
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_stage6_vm::{SpineVmRun, run_program_on_vm};
use std::fmt::Write as _;

fn config_validation_diagnostic(file_name: &str, message: String) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: crate::workspace_manifest::ERR_LIMIT_STACK_LAW.to_string(),
        stage: STAGE_4.to_string(),
        file: file_name.to_string(),
        line: 1,
        col: 1,
        message,
        derivation: vec!["Stage 4 target stack policy validation against Class 1 law".to_string()],
        witness: None,
        fix_hint:
            "ensure 1 <= max_step_stack_bytes <= thread_stack_bytes / 4 and ptr_bytes in {4, 8}"
                .to_string(),
    }
}

fn stack_budget_diagnostic(
    file_name: &str,
    message: String,
    config: &SpinePipelineConfig,
) -> UnifiedDiagnostic {
    let code = if message.starts_with('[')
        && let Some(end) = message.find(']')
    {
        message[1..end].to_string()
    } else if let Some((prefix, _)) = message.split_once(':')
        && prefix.starts_with("E-")
    {
        prefix.to_string()
    } else {
        ERR_E_MEM_STACK_EXCEEDED.to_string()
    };
    UnifiedDiagnostic {
        code,
        stage: STAGE_4.to_string(),
        file: file_name.to_string(),
        line: 1,
        col: 1,
        message,
        derivation: vec![format!(
            "Stage 4 M0-ANF static stack bound check (profile `{}`, limit = {} bytes)",
            config.target_stack_policy.target_profile,
            config.effective_max_step_stack_bytes()
        )],
        witness: Some(format!(
            "max_step_stack_bytes = {}",
            config.effective_max_step_stack_bytes()
        )),
        fix_hint: "reduce local frame sizes or configure a larger target thread_stack_bytes profile in gift.toml [limits.targets.*]"
            .to_string(),
    }
}

/// Embeds Stage 3 THIR, Stage 4 MIR, Stage 5 Wall 2 proof-erasure metadata, and the
/// active target stack policy into the emitted Stage 6A Rust-0 artifact header immediately
/// after `#![forbid(unsafe_code)]`.
fn annotate_rust0_with_compiled_unit(
    lib_rs: &str,
    unit: &CompiledUnit,
    config: &SpinePipelineConfig,
) -> String {
    let summary = summarize_proof_erasure(&unit.verified, &unit.proof_erasure);
    let header = format!(
        "// Spine Stage 3-5 Context: thir_fns={}, thir_exprs={}, mir_folded={}, mir_dce={}, wall2_designs={}, proof_erased_checks={}, proof_retained_checks={}, target_profile={}, stack_budget_bytes={}",
        unit.thir.functions.len(),
        unit.thir.checked_expr_count,
        unit.mir.total_constants_folded,
        unit.mir.total_dead_stmts_removed,
        summary.wall2_verified_designs,
        summary.checks_eliminated,
        summary.checks_retained,
        config.target_stack_policy.target_profile,
        config.effective_max_step_stack_bytes(),
    );
    let mut out = String::with_capacity(lib_rs.len().saturating_add(header.len() + 2));
    let mut inserted = false;
    for line in lib_rs.lines() {
        let _ = writeln!(out, "{line}");
        if !inserted && line.trim() == "#![forbid(unsafe_code)]" {
            let _ = writeln!(out, "{header}");
            inserted = true;
        }
    }
    if !inserted {
        let _ = writeln!(out, "{header}");
    }
    out
}

fn build_check_report(
    units: &[CompiledUnit],
    module_count: usize,
    include_stage6_rust0: bool,
) -> SpineCheckReport {
    let mut checked_expr_count = 0usize;
    let mut constants_folded = 0usize;
    let mut dead_stmts_removed = 0usize;
    let mut wall2_designs_verified = 0usize;

    for unit in units {
        checked_expr_count += unit.thir.checked_expr_count;
        constants_folded += unit.mir.total_constants_folded;
        dead_stmts_removed += unit.mir.total_dead_stmts_removed;
        wall2_designs_verified +=
            summarize_proof_erasure(&unit.verified, &unit.proof_erasure).wall2_verified_designs;
    }

    let mut stages_passed = vec![
        STAGE_1_2.to_string(),
        STAGE_3.to_string(),
        STAGE_4.to_string(),
        STAGE_5.to_string(),
    ];
    if include_stage6_rust0 {
        stages_passed.push(STAGE_6_RUST0.to_string());
    }

    SpineCheckReport {
        stages_passed,
        module_count,
        checked_expr_count,
        constants_folded,
        dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    }
}

fn compile_program_to_unit_with_config(
    file_name: &str,
    program: &Program,
    config: &SpinePipelineConfig,
) -> Result<CompiledUnit, Vec<UnifiedDiagnostic>> {
    if let Err(err) = config.validate() {
        return Err(vec![config_validation_diagnostic(file_name, err)]);
    }

    let thir = check_program_to_thir(program).map_err(|ds| {
        ds.into_iter()
            .map(|d| from_stage3(file_name, d))
            .collect::<Vec<_>>()
    })?;
    let mir = lower_and_optimize_mir(program).map_err(|ds| {
        ds.into_iter()
            .map(|d| from_stage4(file_name, d))
            .collect::<Vec<_>>()
    })?;
    if let Err(err) = verify_program_stack_budget(program, config) {
        return Err(vec![stack_budget_diagnostic(file_name, err, config)]);
    }
    let verified = verify_program_spine(program).map_err(|ds| {
        ds.into_iter()
            .map(|d| from_stage5(file_name, d))
            .collect::<Vec<_>>()
    })?;
    let proof_erasure = derive_proof_erasure_if_enabled(program, &verified, config);
    Ok(CompiledUnit {
        file: file_name.to_string(),
        program: program.clone(),
        thir,
        mir,
        verified,
        proof_erasure,
    })
}

fn emit_compiled_unit_rust0_with_config(
    crate_name: &str,
    unit: &CompiledUnit,
    config: &SpinePipelineConfig,
) -> Result<SpineRustArtifact, Vec<UnifiedDiagnostic>> {
    let optimized_program = apply_mir_optimizations_with_config(&unit.program, &unit.mir, config);
    let mut rust_artifact = emit_program_rust0(crate_name, &optimized_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_E_CGN_RUST0_EMIT.to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: unit.file.clone(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec!["Stage 6A Rust-0 lowering failed".to_string()],
            witness: None,
            fix_hint: "check generated function/design types and signatures".to_string(),
        }]
    })?;
    rust_artifact.lib_rs = annotate_rust0_with_compiled_unit(&rust_artifact.lib_rs, unit, config);
    Ok(rust_artifact)
}

fn run_compiled_unit_on_vm_with_config(
    unit: &CompiledUnit,
    entry_fn: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let optimized_program = apply_mir_optimizations_with_config(&unit.program, &unit.mir, config);
    run_program_on_vm(&optimized_program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_E_VM_EXEC_FAILED.to_string(),
            stage: STAGE_6_VM.to_string(),
            file: unit.file.clone(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!("Stage 6B VM execution of `{entry_fn}`")],
            witness: None,
            fix_hint: "verify entry function name, parameters, and checked arithmetic bounds"
                .to_string(),
        }]
    })
}

fn run_stages_1_to_5_with_config(
    files: &[SourceFile],
    config: &SpinePipelineConfig,
) -> Result<(SpineCheckReport, Vec<CompiledUnit>), Vec<UnifiedDiagnostic>> {
    if let Err(err) = config.validate() {
        let first_file = files.first().map_or("<workspace>", |f| f.path.as_str());
        return Err(vec![config_validation_diagnostic(first_file, err)]);
    }

    // Stage 0: Zero-loss Surface Ergonomics Desugaring (pipes, closures, or-patterns, spreads, .Variant)
    let mut desugared_files = Vec::with_capacity(files.len());
    let mut stage0_direct_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let mut stage0_fallback_notes: Vec<(String, UnifiedDiagnostic)> = Vec::new();

    for f in files {
        let canonical = match crate::surface_desugarer::desugar_surface_gift(&f.content) {
            Ok(rep) => rep.canonical_source,
            Err(desugar_err) => {
                let parsed = parse_desugar_diagnostic(&f.path, &f.content, &desugar_err);
                if is_direct_stage0_error(&parsed.code) {
                    stage0_direct_diags.push(parsed);
                } else if !is_stage0_lexer_error(&parsed.code) {
                    stage0_fallback_notes.push((f.path.clone(), parsed));
                }
                f.content.clone()
            }
        };
        desugared_files.push(SourceFile {
            path: f.path.clone(),
            content: canonical,
        });
    }

    if !stage0_direct_diags.is_empty() {
        stage0_direct_diags.truncate(config.max_diagnostics);
        return Err(stage0_direct_diags);
    }

    // Stage 1-2: Lossless CST + Parse + Cross-Module Linker
    let resolved = lower_sources_to_resolved(&desugared_files).map_err(|ds| {
        let mut mapped = ds
            .into_iter()
            .map(|d| {
                let mut unified = from_stage1(d);
                for (path, note) in &stage0_fallback_notes {
                    if *path == unified.file {
                        unified.derivation.push(format!(
                            "Stage 0 surface lowering [{}] at {}:{}:{}: {}",
                            note.code, note.file, note.line, note.col, note.message
                        ));
                    }
                }
                unified
            })
            .collect::<Vec<_>>();
        mapped.truncate(config.max_diagnostics);
        mapped
    })?;

    let mut compiled_units = Vec::with_capacity(resolved.topo_order.len());
    let mut all_diags = Vec::new();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };

        match compile_program_to_unit_with_config(&unit.file, &unit.program, config) {
            Ok(compiled) => compiled_units.push(compiled),
            Err(diags) => all_diags.extend(diags),
        }
    }

    if !all_diags.is_empty() {
        all_diags.truncate(config.max_diagnostics);
        return Err(all_diags);
    }

    let report = build_check_report(&compiled_units, resolved.units.len(), false);
    Ok((report, compiled_units))
}

/// Runs Stages 3 through 5 directly on a resolved in-memory `Program` AST under `config`.
pub fn spine_check_program_with_config(
    file_name: &str,
    program: &Program,
    config: &SpinePipelineConfig,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit_with_config(file_name, program, config)?;
    Ok(build_check_report(&[unit], 1, false))
}

/// Runs Stages 3 through 5 directly on a resolved in-memory `Program` AST
/// (shared core for canonical `v27_unified_direct_lower` / `p1_canonical` lowering).
pub fn spine_check_program(
    file_name: &str,
    program: &Program,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    spine_check_program_with_config(file_name, program, &SpinePipelineConfig::default())
}

/// Runs Stages 3 through 6A directly on an in-memory `Program` AST under `config`.
pub fn spine_build_program_with_config(
    crate_name: &str,
    file_name: &str,
    program: &Program,
    config: &SpinePipelineConfig,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit_with_config(file_name, program, config)?;
    let rust_artifact = emit_compiled_unit_rust0_with_config(crate_name, &unit, config)?;
    let report = build_check_report(&[unit], 1, true);
    Ok(SpineBuildOutput {
        check_report: report,
        rust_artifact,
    })
}

/// Runs Stages 3 through 6A directly on an in-memory `Program` AST.
pub fn spine_build_program(
    crate_name: &str,
    file_name: &str,
    program: &Program,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    spine_build_program_with_config(
        crate_name,
        file_name,
        program,
        &SpinePipelineConfig::default(),
    )
}

/// Runs Stages 3 through 6B directly on an in-memory `Program` AST under `config`.
pub fn spine_run_program_with_config(
    file_name: &str,
    program: &Program,
    entry_fn: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit_with_config(file_name, program, config)?;
    run_compiled_unit_on_vm_with_config(&unit, entry_fn, config)
}

/// Runs Stages 3 through 6B directly on an in-memory `Program` AST.
pub fn spine_run_program(
    file_name: &str,
    program: &Program,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    spine_run_program_with_config(
        file_name,
        program,
        entry_fn,
        &SpinePipelineConfig::default(),
    )
}

/// Runs Stages 1 through 5 across a multi-file workspace under an explicit [`SpinePipelineConfig`].
pub fn spine_check_workspace_with_config(
    files: &[SourceFile],
    config: &SpinePipelineConfig,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let (report, _) = run_stages_1_to_5_with_config(files, config)?;
    Ok(report)
}

/// Runs Stages 1 through 5 across a multi-file workspace.
pub fn spine_check_workspace(
    files: &[SourceFile],
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    spine_check_workspace_with_config(files, &SpinePipelineConfig::default())
}

/// Runs Stages 1 through 5 on a single `.gift` source file under an explicit [`SpinePipelineConfig`].
pub fn spine_check_source_with_config(
    file_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    spine_check_workspace_with_config(&files, config)
}

/// Runs Stages 1 through 5 on a single `.gift` source file.
pub fn spine_check_source(
    file_name: &str,
    source: &str,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    spine_check_source_with_config(file_name, source, &SpinePipelineConfig::default())
}

/// Runs Stages 1 through 6A on a single `.gift` source file under an explicit [`SpinePipelineConfig`],
/// emitting a complete `#![forbid(unsafe_code)]` Rust 2024 crate.
pub fn spine_build_source_with_config(
    crate_name: &str,
    file_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    let (mut report, units) = run_stages_1_to_5_with_config(&files, config)?;
    let unit = units.into_iter().next().ok_or_else(|| {
        vec![UnifiedDiagnostic {
            code: ERR_E_CGN_EMPTY_PROGRAM.to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: "no compiled module available for Rust-0 emission".to_string(),
            derivation: vec!["Stage 1-5 yielded zero modules".to_string()],
            witness: None,
            fix_hint: "ensure the input .gift file declares at least one function or design"
                .to_string(),
        }]
    })?;

    let rust_artifact = emit_compiled_unit_rust0_with_config(crate_name, &unit, config)?;

    report.stages_passed.push(STAGE_6_RUST0.to_string());
    Ok(SpineBuildOutput {
        check_report: report,
        rust_artifact,
    })
}

/// Runs Stages 1 through 6A on a single `.gift` source file, emitting a complete
/// `#![forbid(unsafe_code)]` Rust 2024 crate.
pub fn spine_build_source(
    crate_name: &str,
    file_name: &str,
    source: &str,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    spine_build_source_with_config(
        crate_name,
        file_name,
        source,
        &SpinePipelineConfig::default(),
    )
}

/// Runs Stages 1 through 6B on a single `.gift` source file under an explicit [`SpinePipelineConfig`].
pub fn spine_run_source_with_config(
    file_name: &str,
    source: &str,
    entry_fn: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    let (_, units) = run_stages_1_to_5_with_config(&files, config)?;
    let unit = units.into_iter().next().ok_or_else(|| {
        vec![UnifiedDiagnostic {
            code: ERR_E_VM_EMPTY_PROGRAM.to_string(),
            stage: STAGE_6_VM.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: "no compiled module available for VM execution".to_string(),
            derivation: vec!["Stage 1-5 yielded zero modules".to_string()],
            witness: None,
            fix_hint: "provide a valid .gift module containing the entry function".to_string(),
        }]
    })?;

    run_compiled_unit_on_vm_with_config(&unit, entry_fn, config)
}

/// Runs Stages 1 through 6B on a single `.gift` source file, compiling and executing
/// `entry_fn` on the full-feature deterministic `gift-vm` with exact `wcf_upper` fuel bound.
pub fn spine_run_source(
    file_name: &str,
    source: &str,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    spine_run_source_with_config(file_name, source, entry_fn, &SpinePipelineConfig::default())
}
