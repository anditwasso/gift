// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Core 6-stage single-spine check, build, and VM run orchestration.

use super::diagnostics::{
    from_stage1, from_stage3, from_stage4, from_stage5, is_direct_stage0_error,
    is_stage0_lexer_error, parse_desugar_diagnostic,
};
use super::mir_opt::apply_mir_optimizations_to_program;
use super::{
    CompiledUnit, STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, STAGE_6_RUST0, STAGE_6_VM,
    SpineBuildOutput, SpineCheckReport, UnifiedDiagnostic,
};
use crate::Program;
use crate::spine_stage1_cst_hir::{SourceFile, lower_sources_to_resolved};
use crate::spine_stage3_thir::check_program_to_thir;
use crate::spine_stage4_mir::lower_and_optimize_mir;
use crate::spine_stage5_verify::{derive_proof_erasure_metadata, verify_program_spine};
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_stage6_vm::{SpineVmRun, run_program_on_vm};
use std::fmt::Write as _;

/// Embeds Stage 3 THIR, Stage 4 MIR, and Stage 5 Wall 2 proof-erasure metadata into
/// the emitted Stage 6A Rust-0 artifact header immediately after `#![forbid(unsafe_code)]`.
fn annotate_rust0_with_compiled_unit(lib_rs: &str, unit: &CompiledUnit) -> String {
    let total_checks_eliminated: usize =
        unit.proof_erasure.iter().map(|m| m.checks_eliminated).sum();
    let total_checks_retained: usize = unit.proof_erasure.iter().map(|m| m.checks_retained).sum();
    let wall2_verified_designs = unit
        .verified
        .design_certs
        .iter()
        .filter(|c| c.wall2_verified)
        .count();
    let header = format!(
        "// Spine Stage 3-5 Context: thir_fns={}, thir_exprs={}, mir_folded={}, mir_dce={}, wall2_designs={}, proof_erased_checks={}, proof_retained_checks={}",
        unit.thir.functions.len(),
        unit.thir.checked_expr_count,
        unit.mir.total_constants_folded,
        unit.mir.total_dead_stmts_removed,
        wall2_verified_designs,
        total_checks_eliminated,
        total_checks_retained,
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

fn compile_program_to_unit(
    file_name: &str,
    program: &Program,
) -> Result<CompiledUnit, Vec<UnifiedDiagnostic>> {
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
    let verified = verify_program_spine(program).map_err(|ds| {
        ds.into_iter()
            .map(|d| from_stage5(file_name, d))
            .collect::<Vec<_>>()
    })?;
    let proof_erasure = derive_proof_erasure_metadata(program, &verified);
    Ok(CompiledUnit {
        file: file_name.to_string(),
        program: program.clone(),
        thir,
        mir,
        verified,
        proof_erasure,
    })
}

fn emit_compiled_unit_rust0(
    crate_name: &str,
    unit: &CompiledUnit,
) -> Result<SpineRustArtifact, Vec<UnifiedDiagnostic>> {
    let optimized_program = apply_mir_optimizations_to_program(&unit.program, &unit.mir);
    let mut rust_artifact = emit_program_rust0(crate_name, &optimized_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-RUST0-EMIT".to_string(),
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
    rust_artifact.lib_rs = annotate_rust0_with_compiled_unit(&rust_artifact.lib_rs, unit);
    Ok(rust_artifact)
}

fn run_compiled_unit_on_vm(
    unit: &CompiledUnit,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let optimized_program = apply_mir_optimizations_to_program(&unit.program, &unit.mir);
    run_program_on_vm(&optimized_program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-VM-EXEC-FAILED".to_string(),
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

fn run_stages_1_to_5(
    files: &[SourceFile],
) -> Result<(SpineCheckReport, Vec<CompiledUnit>), Vec<UnifiedDiagnostic>> {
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
        return Err(stage0_direct_diags);
    }

    // Stage 1-2: Lossless CST + Parse + Cross-Module Linker
    let resolved = lower_sources_to_resolved(&desugared_files).map_err(|ds| {
        ds.into_iter()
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
            .collect::<Vec<_>>()
    })?;

    let mut checked_expr_count = 0usize;
    let mut constants_folded = 0usize;
    let mut dead_stmts_removed = 0usize;
    let mut wall2_designs_verified = 0usize;
    let mut compiled_units = Vec::with_capacity(resolved.topo_order.len());
    let mut all_diags = Vec::new();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };

        // Stage 3: THIR (HM Type Inference + Rémy Effect Row + Coherence)
        let thir = match check_program_to_thir(&unit.program) {
            Ok(thir) => {
                checked_expr_count += thir.checked_expr_count;
                thir
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage3(&unit.file, d)));
                continue;
            }
        };

        // Stage 4: MIR/SSA + CFG Ownership + Maranget Decision Trees
        let mir = match lower_and_optimize_mir(&unit.program) {
            Ok(mir) => {
                constants_folded += mir.total_constants_folded;
                dead_stmts_removed += mir.total_dead_stmts_removed;
                mir
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage4(&unit.file, d)));
                continue;
            }
        };

        // Stage 5: WP VCGen + Live Wall 2 GFC1 Verification + Proof-Erasure Metadata
        let verified = match verify_program_spine(&unit.program) {
            Ok(ver) => {
                wall2_designs_verified +=
                    ver.design_certs.iter().filter(|c| c.wall2_verified).count();
                ver
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage5(&unit.file, d)));
                continue;
            }
        };
        let proof_erasure = derive_proof_erasure_metadata(&unit.program, &verified);

        compiled_units.push(CompiledUnit {
            file: unit.file.clone(),
            program: unit.program.clone(),
            thir,
            mir,
            verified,
            proof_erasure,
        });
    }

    if !all_diags.is_empty() {
        return Err(all_diags);
    }

    let report = SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
        ],
        module_count: resolved.units.len(),
        checked_expr_count,
        constants_folded,
        dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    };

    Ok((report, compiled_units))
}

/// Runs Stages 3 through 5 directly on a resolved in-memory `Program` AST
/// (shared core for canonical `v27_unified_direct_lower` / `p1_canonical` lowering).
pub fn spine_check_program(
    file_name: &str,
    program: &Program,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit(file_name, program)?;
    let wall2_designs_verified = unit
        .verified
        .design_certs
        .iter()
        .filter(|c| c.wall2_verified)
        .count();
    Ok(SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
        ],
        module_count: 1,
        checked_expr_count: unit.thir.checked_expr_count,
        constants_folded: unit.mir.total_constants_folded,
        dead_stmts_removed: unit.mir.total_dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    })
}

/// Runs Stages 3 through 6A directly on an in-memory `Program` AST.
pub fn spine_build_program(
    crate_name: &str,
    file_name: &str,
    program: &Program,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit(file_name, program)?;
    let wall2_designs_verified = unit
        .verified
        .design_certs
        .iter()
        .filter(|c| c.wall2_verified)
        .count();
    let rust_artifact = emit_compiled_unit_rust0(crate_name, &unit)?;
    let report = SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
            STAGE_6_RUST0.to_string(),
        ],
        module_count: 1,
        checked_expr_count: unit.thir.checked_expr_count,
        constants_folded: unit.mir.total_constants_folded,
        dead_stmts_removed: unit.mir.total_dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    };
    Ok(SpineBuildOutput {
        check_report: report,
        rust_artifact,
    })
}

/// Runs Stages 3 through 6B directly on an in-memory `Program` AST.
pub fn spine_run_program(
    file_name: &str,
    program: &Program,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let unit = compile_program_to_unit(file_name, program)?;
    run_compiled_unit_on_vm(&unit, entry_fn)
}

/// Runs Stages 1 through 5 across a multi-file workspace.
pub fn spine_check_workspace(
    files: &[SourceFile],
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let (report, _) = run_stages_1_to_5(files)?;
    Ok(report)
}

/// Runs Stages 1 through 5 on a single `.gift` source file.
pub fn spine_check_source(
    file_name: &str,
    source: &str,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    spine_check_workspace(&files)
}

/// Runs Stages 1 through 6A on a single `.gift` source file, emitting a complete
/// `#![forbid(unsafe_code)]` Rust 2024 crate.
pub fn spine_build_source(
    crate_name: &str,
    file_name: &str,
    source: &str,
) -> Result<SpineBuildOutput, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    let (mut report, units) = run_stages_1_to_5(&files)?;
    let unit = units.into_iter().next().ok_or_else(|| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-EMPTY-PROGRAM".to_string(),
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

    let rust_artifact = emit_compiled_unit_rust0(crate_name, &unit)?;

    report.stages_passed.push(STAGE_6_RUST0.to_string());
    Ok(SpineBuildOutput {
        check_report: report,
        rust_artifact,
    })
}

/// Runs Stages 1 through 6B on a single `.gift` source file, compiling and executing
/// `entry_fn` on the full-feature deterministic `gift-vm` with exact `wcf_upper` fuel bound.
pub fn spine_run_source(
    file_name: &str,
    source: &str,
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let files = vec![SourceFile {
        path: file_name.to_string(),
        content: source.to_string(),
    }];
    let (_, units) = run_stages_1_to_5(&files)?;
    let unit = units.into_iter().next().ok_or_else(|| {
        vec![UnifiedDiagnostic {
            code: "E-VM-EMPTY-PROGRAM".to_string(),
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

    run_compiled_unit_on_vm(&unit, entry_fn)
}
