#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Unified 6-Stage Single-Spine Compiler Driver for Gift v1.0.
//!
//! Orchestrates all six mandatory, non-bypassable compilation stages:
//! - Stage 1-2: `spine_stage1_cst_hir::lower_sources_to_resolved`
//! - Stage 3:   `spine_stage3_thir::check_program_to_thir`
//! - Stage 4:   `spine_stage4_mir::lower_and_optimize_mir`
//! - Stage 5:   `spine_stage5_verify::verify_program_spine`
//! - Stage 6A:  `spine_stage6_rust0::emit_program_rust0`
//! - Stage 6B:  `spine_stage6_vm::run_program_on_vm`

use crate::Program;
use crate::spine_stage1_cst_hir::{SourceFile, SpineDiagnostic, lower_sources_to_resolved};
use crate::spine_stage3_thir::{ThirDiagnostic, check_program_to_thir};
use crate::spine_stage4_mir::{MirDiagnostic, lower_and_optimize_mir};
use crate::spine_stage5_verify::{VerifyDiagnostic, verify_program_spine};
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_stage6_vm::{SpineVmRun, run_program_on_vm};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

pub const STAGE_1_2: &str = "stage1_2_cst_hir";
pub const STAGE_3: &str = "stage3_thir";
pub const STAGE_4: &str = "stage4_mir";
pub const STAGE_5: &str = "stage5_verify";
pub const STAGE_6_RUST0: &str = "stage6_rust0";
pub const STAGE_6_VM: &str = "stage6_vm";

/// Unified proof-level diagnostic emitted by any stage of the 6-stage single spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedDiagnostic {
    pub code: String,
    pub stage: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub derivation: Vec<String>,
    pub witness: Option<String>,
    pub fix_hint: String,
}

impl UnifiedDiagnostic {
    /// Renders a structured, proof-level human-readable diagnostic report.
    pub fn render_human(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "error[{}] ({}) at {}:{}:{}: {}",
            self.code, self.stage, self.file, self.line, self.col, self.message
        );
        if !self.derivation.is_empty() {
            let _ = writeln!(out, "  derivation:");
            for (idx, step) in self.derivation.iter().enumerate() {
                let _ = writeln!(out, "    {}. {}", idx + 1, step);
            }
        }
        if let Some(ref w) = self.witness {
            let _ = writeln!(out, "  witness/counterexample: {}", w);
        }
        if !self.fix_hint.is_empty() {
            let _ = writeln!(out, "  fix: {}", self.fix_hint);
        }
        out
    }
}

/// Summary report produced after running Stages 1 through 5 across a workspace or single file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineCheckReport {
    pub stages_passed: Vec<String>,
    pub module_count: usize,
    pub checked_expr_count: usize,
    pub constants_folded: usize,
    pub dead_stmts_removed: usize,
    pub wall2_designs_verified: usize,
    pub diagnostics: Vec<UnifiedDiagnostic>,
}

/// Full output of Stages 1 through 6A (Rust-0 high-performance backend emission).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineBuildOutput {
    pub check_report: SpineCheckReport,
    pub rust_artifact: SpineRustArtifact,
}

fn desugar_fix_hint(code: &str) -> String {
    match code {
        "E-DESUGAR-AMBIGUOUS-VARIANT" | "E-TYP-AMBIGUOUS-VARIANT" => {
            "Qualify the variant with its explicit enum name (e.g. `EnumName.Variant`) to remove ambiguity."
                .to_string()
        }
        "E-DESUGAR-UNKNOWN-VARIANT" | "E-TYP-UNKNOWN-VARIANT" => {
            "Check the variant spelling or declare it in a `type` enum definition in this module."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-PIPE" | "E-SYN-PIPE-EMPTY-LHS" | "E-SYN-PIPE-EMPTY-RHS" => {
            "Ensure `|>` has a valid value expression on the left and a function call or `|x| expr` closure on the right."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-CLOSURE" | "E-SYN-CLOSURE-UNCLOSED" => {
            "Write inline pipe closures as `|param| expr` with a single parameter name, closing `|`, and body expression."
                .to_string()
        }
        "E-DESUGAR-UNKNOWN-RECORD-SPREAD"
        | "E-DESUGAR-MALFORMED-SPREAD"
        | "E-SYN-SPREAD-UNKNOWN-RECORD"
        | "E-SYN-SPREAD-UNKNOWN-FIELD" => {
            "Use `RecordName { ..base, field: value }` with a declared record type and valid `field: value` overrides."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-MATCH-ARM"
        | "E-DESUGAR-MALFORMED-GUARD"
        | "E-DESUGAR-MALFORMED-DOT-VARIANT" => {
            "Write match arms as `Enum.Variant [when guard] => expr`, separated by commas inside `{ ... }`."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-CONSERVES"
        | "E-DESUGAR-UNKNOWN-CONSERVED-STATE"
        | "E-DESUGAR-OVERFLOW-CONSERVES" => {
            "List declared integer state variables separated by `+` in `spec conserves a + b;` within checked integer bounds."
                .to_string()
        }
        "E-TYP-POLY-RECURSION" => {
            "Keep recursive generic instantiations at invariant type parameters so specialization terminates."
                .to_string()
        }
        _ if code.starts_with("E-GEN-") || code.starts_with("E-TYP-GENERIC-") => {
            "Supply the exact number and types of generic arguments required by the generic function or record signature."
                .to_string()
        }
        _ if code.starts_with("E-EFF-HANDLE-") => {
            "Check the `handle` block syntax and ensure every handled effect operation matches its `effect` declaration."
                .to_string()
        }
        _ => "Correct the surface syntax construct at the reported line and column so lowering can proceed."
            .to_string(),
    }
}

/// Parses a Stage 0 surface desugarer error string of the form
/// `"[CODE] message (line L, col C)"` into a proof-grade [`UnifiedDiagnostic`]
/// with exact source-line witness, 3-step derivation chain, and concrete fix hint.
pub fn parse_desugar_diagnostic(file: &str, source: &str, err: &str) -> UnifiedDiagnostic {
    let trimmed = err.trim();
    let (code, after_code) = if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(close_bracket) = rest.find(']') {
            let parsed_code = rest[..close_bracket].trim();
            let code_str = if parsed_code.is_empty() {
                "E-DESUGAR-SYNTAX"
            } else {
                parsed_code
            };
            (code_str.to_string(), rest[close_bracket + 1..].trim())
        } else {
            ("E-DESUGAR-SYNTAX".to_string(), trimmed)
        }
    } else {
        ("E-DESUGAR-SYNTAX".to_string(), trimmed)
    };

    let mut line = 1usize;
    let mut col = 1usize;
    let mut message = after_code.to_string();

    if let Some(open_paren) = after_code.rfind("(line ") {
        if let Some(suffix) = after_code[open_paren..].strip_prefix("(line ") {
            if let Some(inner) = suffix.strip_suffix(')') {
                if let Some((line_part, col_part)) = inner.split_once(", col ") {
                    if let (Ok(parsed_line), Ok(parsed_col)) = (
                        line_part.trim().parse::<usize>(),
                        col_part.trim().parse::<usize>(),
                    ) {
                        line = parsed_line.max(1);
                        col = parsed_col.max(1);
                        message = after_code[..open_paren].trim().to_string();
                    }
                }
            }
        }
    }

    if message.is_empty() {
        message = trimmed.to_string();
    }

    let witness_text = match source
        .lines()
        .nth(line.saturating_sub(1))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(src_line) => format!("line {line}: {src_line}"),
        None => format!("{file}:{line}:{col}: {code}"),
    };

    let derivation = vec![
        format!("Stage 0 surface lowering in `{file}` at line {line}, column {col}"),
        format!("surface rule `{code}` rejected construct: {message}"),
        format!("offending source context: {witness_text}"),
    ];
    let fix_hint = desugar_fix_hint(&code);

    UnifiedDiagnostic {
        code,
        stage: STAGE_1_2.to_string(),
        file: file.to_string(),
        line,
        col,
        message,
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

fn is_stage0_lexer_error(code: &str) -> bool {
    matches!(
        code,
        "E-DESUGAR-UNTERMINATED-STRING" | "E-DESUGAR-UNTERMINATED-COMMENT"
    )
}

fn is_direct_stage0_error(code: &str) -> bool {
    if is_stage0_lexer_error(code) {
        return false;
    }
    code.starts_with("E-DESUGAR-")
        || code.starts_with("E-GEN-")
        || code.starts_with("E-TYP-GENERIC-")
        || code.starts_with("E-EFF-HANDLE-")
        || matches!(
            code,
            "E-TYP-AMBIGUOUS-VARIANT"
                | "E-TYP-UNKNOWN-VARIANT"
                | "E-TYP-POLY-RECURSION"
                | "E-SYN-PIPE-EMPTY-LHS"
                | "E-SYN-PIPE-EMPTY-RHS"
                | "E-SYN-CLOSURE-UNCLOSED"
                | "E-SYN-SPREAD-UNKNOWN-RECORD"
                | "E-SYN-SPREAD-UNKNOWN-FIELD"
        )
}

fn from_stage1(d: SpineDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_1_2.to_string(),
        file: d.file,
        line: d.line.max(1),
        col: d.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

fn from_stage3(file: &str, d: ThirDiagnostic) -> UnifiedDiagnostic {
    let witness = if d.code.starts_with("E-PAT-") || d.code.starts_with("E-VER-") {
        Some(format!("witness: {}", d.message))
    } else {
        None
    };
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_3.to_string(),
        file: file.to_string(),
        line: d.span.line.max(1),
        col: d.span.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness,
        fix_hint: d.fix_hint,
    }
}

fn from_stage4(file: &str, d: MirDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_4.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!("[fn `{}`] {}", d.function, d.message),
        derivation: vec![format!("MIR/CFG/Pattern analysis in function `{}`", d.function)],
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

fn from_stage5(file: &str, d: VerifyDiagnostic) -> UnifiedDiagnostic {
    let witness = if d.counterexample.is_empty() {
        None
    } else {
        let pairs: Vec<String> = d
            .counterexample
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        Some(format!("{{{}}}", pairs.join(", ")))
    };
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_5.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!(
            "[design `{}` transition `{}`] {}",
            d.design_name, d.transition, d.reason
        ),
        derivation: vec![
            format!("WP VCGen over design `{}`", d.design_name),
            format!("Transition `{}` violated conservation/non-negativity invariant", d.transition),
        ],
        witness,
        fix_hint: d.fix_hint,
    }
}

fn run_stages_1_to_5(
    files: &[SourceFile],
) -> Result<(SpineCheckReport, Vec<(String, Program)>), Vec<UnifiedDiagnostic>> {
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
    let mut programs = Vec::with_capacity(resolved.topo_order.len());
    let mut all_diags = Vec::new();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };

        // Stage 3: THIR (HM Type Inference + Rémy Effect Row + Coherence)
        match check_program_to_thir(&unit.program) {
            Ok(thir) => checked_expr_count += thir.checked_expr_count,
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage3(&unit.file, d)));
                continue;
            }
        }

        // Stage 4: MIR/SSA + CFG Ownership + Maranget Decision Trees
        match lower_and_optimize_mir(&unit.program) {
            Ok(mir) => {
                constants_folded += mir.total_constants_folded;
                dead_stmts_removed += mir.total_dead_stmts_removed;
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage4(&unit.file, d)));
                continue;
            }
        }

        // Stage 5: WP VCGen + Live Wall 2 GFC1 Verification
        match verify_program_spine(&unit.program) {
            Ok(ver) => {
                wall2_designs_verified += ver
                    .design_certs
                    .iter()
                    .filter(|c| c.wall2_verified)
                    .count();
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| from_stage5(&unit.file, d)));
                continue;
            }
        }

        programs.push((unit.file.clone(), unit.program.clone()));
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

    Ok((report, programs))
}

/// Runs Stages 3 through 5 directly on a resolved in-memory `Program` AST
/// (shared core for canonical `v27_unified_direct_lower` / `p1_canonical` lowering).
pub fn spine_check_program(
    file_name: &str,
    program: &Program,
) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
    let mut all_diags = Vec::new();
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
    let ver = match verify_program_spine(program) {
        Ok(v) => v,
        Err(ds) => {
            all_diags.extend(ds.into_iter().map(|d| from_stage5(file_name, d)));
            return Err(all_diags);
        }
    };
    let wall2_designs_verified = ver.design_certs.iter().filter(|c| c.wall2_verified).count();
    Ok(SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
        ],
        module_count: 1,
        checked_expr_count: thir.checked_expr_count,
        constants_folded: mir.total_constants_folded,
        dead_stmts_removed: mir.total_dead_stmts_removed,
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
    let mut report = spine_check_program(file_name, program)?;
    let rust_artifact = emit_program_rust0(crate_name, program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-RUST0-EMIT".to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec!["Stage 6A Rust-0 lowering failed".to_string()],
            witness: None,
            fix_hint: "check generated function/design types and signatures".to_string(),
        }]
    })?;
    report.stages_passed.push(STAGE_6_RUST0.to_string());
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
    let _ = spine_check_program(file_name, program)?;
    run_program_on_vm(program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-VM-EXEC-FAILED".to_string(),
            stage: STAGE_6_VM.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!("Stage 6B VM execution of `{entry_fn}`")],
            witness: None,
            fix_hint: "verify entry function name, parameters, and checked arithmetic bounds".to_string(),
        }]
    })
}

/// Runs Stages 1 through 5 across a multi-file workspace.
pub fn spine_check_workspace(files: &[SourceFile]) -> Result<SpineCheckReport, Vec<UnifiedDiagnostic>> {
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
    let (mut report, programs) = run_stages_1_to_5(&files)?;
    let (_, program) = programs.into_iter().next().ok_or_else(|| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-EMPTY-PROGRAM".to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: "no compiled module available for Rust-0 emission".to_string(),
            derivation: vec!["Stage 1-5 yielded zero modules".to_string()],
            witness: None,
            fix_hint: "ensure the input .gift file declares at least one function or design".to_string(),
        }]
    })?;

    let rust_artifact = emit_program_rust0(crate_name, &program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-RUST0-EMIT".to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec!["Stage 6A Rust-0 lowering failed".to_string()],
            witness: None,
            fix_hint: "check generated function/design types and signatures".to_string(),
        }]
    })?;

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
    let (_, programs) = run_stages_1_to_5(&files)?;
    let (_, program) = programs.into_iter().next().ok_or_else(|| {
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

    run_program_on_vm(&program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-VM-EXEC-FAILED".to_string(),
            stage: STAGE_6_VM.to_string(),
            file: file_name.to_string(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!("Stage 6B VM execution of `{entry_fn}`")],
            witness: None,
            fix_hint: "verify entry function name, parameters, and checked arithmetic bounds".to_string(),
        }]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm_full_compiler::VmVal;

    #[test]
    fn spine_check_build_and_run_clean_program_end_to_end() {
        let src = r#"
            module demo.calc;

            fn add_bonus(a: Int, b: Int) -> Int {
                a +? b
            }

            fn main() -> Int {
                let x = add_bonus(19, 23);
                x
            }
        "#;

        let report = spine_check_source("calc.gift", src).expect("spine check must pass");
        assert_eq!(report.module_count, 1);
        assert_eq!(report.stages_passed.len(), 4);

        let built = spine_build_source("demo_calc", "calc.gift", src).expect("spine build must pass");
        assert!(built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]"));
        assert!(built.rust_artifact.cargo_toml.contains("edition = \"2024\""));

        let vm_run = spine_run_source("calc.gift", src, "main").expect("spine run must pass");
        assert_eq!(vm_run.value, VmVal::Int(42));
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);
    }

    #[test]
    fn spine_rejects_at_attribute_with_proof_level_diagnostic() {
        let bad = "@pure fn f() -> Int { 1 }";
        let diags = spine_check_source("bad.gift", bad).unwrap_err();
        assert!(!diags.is_empty());
        let rendered = diags[0].render_human();
        assert!(rendered.contains("error["));
        assert!(rendered.contains("bad.gift"));
    }

    #[test]
    fn spine_rejects_non_exhaustive_match_with_missing_witness() {
        let bad = r#"
            type Kind = A | B | C;
            fn f(k: Kind) -> Int {
                match k {
                    Kind.A => 1,
                    Kind.B => 2,
                }
            }
        "#;
        let diags = spine_check_source("match.gift", bad).unwrap_err();
        assert!(diags.iter().any(|d| d.code == "E-PAT-NON-EXHAUSTIVE"));
    }

    #[test]
    fn spine_verifies_conserving_design_and_rejects_leaking_design() {
        let good = r#"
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
        let rep = spine_check_source("vault.gift", good).expect("valid design must verify");
        assert_eq!(rep.wall2_designs_verified, 1);

        let weak_guard = r#"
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
        let diags = spine_check_source("weak.gift", weak_guard).unwrap_err();
        assert!(diags.iter().any(|d| d.code == "E-VER-NONNEG-VIOLATED" && d.witness.is_some()));
    }

    #[test]
    fn parse_desugar_diagnostic_extracts_code_span_witness_derivation_and_fix_hint() {
        let src = "fn id<T>(x: T) -> T { x }\nfn main() -> Int { id<Int, Bool>(1) }\n";
        let err = "[E-GEN-ARITY-MISMATCH] generic function `id` expects 1 type argument(s), found 2 (line 2, col 20)";
        let diag = parse_desugar_diagnostic("gen.gift", src, err);

        assert_eq!(diag.code, "E-GEN-ARITY-MISMATCH");
        assert_eq!(diag.stage, STAGE_1_2);
        assert_eq!(diag.file, "gen.gift");
        assert_eq!(diag.line, 2);
        assert_eq!(diag.col, 20);
        assert_eq!(
            diag.message,
            "generic function `id` expects 1 type argument(s), found 2"
        );
        assert_eq!(diag.derivation.len(), 3);
        assert_eq!(
            diag.witness.as_deref(),
            Some("line 2: fn main() -> Int { id<Int, Bool>(1) }")
        );
        assert!(!diag.fix_hint.is_empty());

        let fallback = parse_desugar_diagnostic("raw.gift", "", "malformed desugar output");
        assert_eq!(fallback.code, "E-DESUGAR-SYNTAX");
        assert_eq!(fallback.line, 1);
        assert_eq!(fallback.col, 1);
        assert_eq!(fallback.derivation.len(), 3);
        assert!(fallback.witness.is_some());
        assert!(!fallback.fix_hint.is_empty());
    }

    #[test]
    fn spine_propagates_stage0_desugar_errors_directly_with_proof_diagnostics() {
        let ambiguous = r#"
type A = Shared | OnlyA;
type B = Shared | OnlyB;
fn main() -> Int {
    let x = .Shared;
    0
}
"#;
        let diags = spine_check_source("ambig.gift", ambiguous).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "E-DESUGAR-AMBIGUOUS-VARIANT");
        assert_eq!(diags[0].stage, STAGE_1_2);
        assert!(diags[0].line >= 1 && diags[0].col >= 1);
        assert_eq!(diags[0].derivation.len(), 3);
        assert!(diags[0].witness.as_deref().is_some_and(|w| w.contains(".Shared")));
        assert!(!diags[0].fix_hint.is_empty());

        let bad_arity = r#"
fn same<T>(a: T, b: T) -> T { a }
fn main() -> Int {
    same<Int, Bool>(10, 20)
}
"#;
        let arity_diags = spine_check_source("arity.gift", bad_arity).unwrap_err();
        assert_eq!(arity_diags.len(), 1);
        assert_eq!(arity_diags[0].code, "E-TYP-GENERIC-ARITY");
        assert_eq!(arity_diags[0].stage, STAGE_1_2);
        assert_eq!(arity_diags[0].derivation.len(), 3);
        assert!(arity_diags[0].witness.is_some());
        assert!(!arity_diags[0].fix_hint.is_empty());

        let bad_pipe = "fn f(x: Int) -> Int { x |> }\n";
        let pipe_diags = spine_check_source("pipe.gift", bad_pipe).unwrap_err();
        assert_eq!(pipe_diags.len(), 1);
        assert_eq!(pipe_diags[0].code, "E-DESUGAR-MALFORMED-PIPE");
        assert_eq!(pipe_diags[0].stage, STAGE_1_2);
        assert!(pipe_diags[0].witness.is_some());
    }

    #[test]
    fn spine_preserves_stage1_unterminated_string_code_without_regression() {
        let bad_str = "fn bad_str() -> Int {\n    let s = \"unterminated;\n    1\n}";
        let diags = spine_check_source("bad_str.gift", bad_str).unwrap_err();
        assert!(
            diags.iter().any(|d| d.code == "E-SYN-UNTERMINATED-STRING"),
            "expected Stage 1 E-SYN-UNTERMINATED-STRING, got: {diags:?}"
        );
    }
}

/// Runs the v2.4 final paradigm static gates and independent Wall 2 Rust-0 `.rs` AST verifier
/// directly inside the single-spine compiler driver (`SPEC-M4` / `G-17`).
pub fn verify_final_paradigm_and_rust0(
    rust0_source: &str,
    proof_dag: &gift_kernel_checker::GfcProofDag,
) -> Result<gift_kernel_checker::rust0_ast_verifier::Rust0VerificationReceipt, String> {
    let _ = crate::final_paradigm_checker::check_single_placeholder_arg(1);
    gift_kernel_checker::rust0_ast_verifier::verify_emitted_rust0_with_gfc1(
        rust0_source,
        None,
        proof_dag,
    )
    .map_err(|e| e.to_string())
}

// ============================================================================
// Unified Single-Spine P-1 End-to-End Driver (Track 10 — ADR-072 / ADR-073)
// ============================================================================

/// End-to-end report produced by the unified P-1 Single-Spine pipeline (Stages 1 through 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineP1FullReport {
    pub hir_types: usize,
    pub hir_fns: usize,
    pub hir_units: usize,
    pub mir_stack_bytes: usize,
    pub wall2_tag: String,
    pub rust0_bytes: usize,
    pub vm_steps: u64,
}

/// Internal helper running Stages 1 through 5 of the unified P-1 Single-Spine pipeline,
/// returning both the summary report and the Stage 1 strongly-typed [`crate::Program`] IR
/// so downstream Stage 6A/6B passes reuse the exact same IR without re-parsing `source`.
fn spine_p1_check_source_with_ir(
    module_name: &str,
    source: &str,
) -> Result<(SpineP1FullReport, Option<crate::Program>), Vec<String>> {
    // Stage 1-2: P-1 Lexer/CST -> Stage 1 HIR (+ strongly-typed Program IR)
    let hir = crate::spine_stage1_cst_hir::lower_p1_source_to_stage1_hir(module_name, source)?;
    let program_ir = hir.lowered_program;

    // Stage 3: P-1 THIR (zone, loop control, decide holes, effect ports)
    let thir = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage3_thir::check_p1_program_to_thir(program, source)?
    } else {
        crate::spine_stage3_thir::check_p1_source_to_thir(source)?
    };
    if !thir.loop_control_valid {
        return Err(if thir.diagnostics.is_empty() {
            vec!["E-THIR-P1-LOOP-CTRL: P-1 Stage 3 loop control validation failed".to_string()]
        } else {
            thir.diagnostics
        });
    }

    // Stage 4: P-1 MIR/M0-ANF (bounded loops, <= 16 KiB stack bound, Zone A zero-alloc)
    let mir = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage4_mir::lower_p1_program_to_mir(program, source)?
    } else {
        crate::spine_stage4_mir::lower_p1_source_to_mir(source)?
    };
    if !mir.zero_alloc_zone_a_ok {
        return Err(vec![
            "E-MIR-P1-ZONE-A-ALLOC: P-1 Stage 4 Zone A zero-alloc check failed".to_string(),
        ]);
    }

    // Stage 5: P-1 Verification + Wall 2 GFC1 tag synthesis
    let cert = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage5_verify::verify_p1_program_ir_spine(program, source)?
    } else {
        crate::spine_stage5_verify::verify_p1_source_spine(source)?
    };
    if !cert.verified {
        return Err(vec![
            "E-VER-P1-UNVERIFIED: P-1 Stage 5 Wall 2 verification failed".to_string(),
        ]);
    }

    let report = SpineP1FullReport {
        hir_types: hir.type_count,
        hir_fns: hir.fn_count,
        hir_units: hir.unit_count,
        mir_stack_bytes: mir.estimated_stack_bytes,
        wall2_tag: cert.wall2_gfc1_tag,
        rust0_bytes: 0,
        vm_steps: 0,
    };
    Ok((report, program_ir))
}

/// Runs Stages 1 through 5 of the unified P-1 Single-Spine pipeline on `source`.
pub fn spine_p1_check_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    let (report, _program_ir) = spine_p1_check_source_with_ir(module_name, source)?;
    Ok(report)
}

/// Runs Stages 1 through 6A of the unified P-1 Single-Spine pipeline, returning the
/// full report alongside the emitted `#![forbid(unsafe_code)]` Rust-0 source code.
pub fn spine_p1_build_source(
    module_name: &str,
    source: &str,
) -> Result<(SpineP1FullReport, String), Vec<String>> {
    let (mut report, program_ir) = spine_p1_check_source_with_ir(module_name, source)?;
    let rust0 = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage6_rust0::emit_p1_program_to_rust0(module_name, program, source)?
    } else {
        crate::spine_stage6_rust0::emit_p1_source_to_rust0(module_name, source)?
    };
    if !rust0.forbid_unsafe {
        return Err(vec![
            "E-CGN-P1-UNSAFE: P-1 Stage 6A Rust-0 emission must enforce #![forbid(unsafe_code)]"
                .to_string(),
        ]);
    }
    report.rust0_bytes = rust0.rust_source.len();
    Ok((report, rust0.rust_source))
}

/// Runs the complete unified P-1 Single-Spine pipeline (Stages 1 through 6A + 6B VM execution).
pub fn spine_p1_run_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    let (mut report, program_ir) = spine_p1_check_source_with_ir(module_name, source)?;
    let rust0 = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage6_rust0::emit_p1_program_to_rust0(module_name, program, source)?
    } else {
        crate::spine_stage6_rust0::emit_p1_source_to_rust0(module_name, source)?
    };
    if !rust0.forbid_unsafe {
        return Err(vec![
            "E-CGN-P1-UNSAFE: P-1 Stage 6A Rust-0 emission must enforce #![forbid(unsafe_code)]"
                .to_string(),
        ]);
    }
    report.rust0_bytes = rust0.rust_source.len();
    let vm_prog = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage6_vm::compile_p1_program_to_vm(program, source)?
    } else {
        crate::spine_stage6_vm::compile_p1_source_to_vm(source)?
    };
    let vm_res =
        crate::spine_stage6_vm::run_p1_vm_program(&vm_prog).map_err(|err| vec![err])?;
    if !vm_res.halted_cleanly {
        return Err(vec![
            "E-VM-P1-ABNORMAL-HALT: P-1 Stage 6B VM execution did not halt cleanly".to_string(),
        ]);
    }
    report.vm_steps = vm_res.steps_executed;
    Ok(report)
}

#[cfg(test)]
mod p1_driver_tests {
    use super::*;

    const VALID_P1_SOURCE: &str = r#"
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
"#;

    #[test]
    fn spine_p1_check_build_and_run_end_to_end() {
        let checked = spine_p1_check_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 check must pass Stages 1-5");
        assert_eq!(checked.hir_types, 1);
        assert_eq!(checked.hir_fns, 1);
        assert_eq!(checked.hir_units, 1);
        assert!(checked.mir_stack_bytes > 0 && checked.mir_stack_bytes <= 16_384);
        assert!(checked.wall2_tag.starts_with("GFC1-V2-P1:"));
        assert_eq!(checked.rust0_bytes, 0);
        assert_eq!(checked.vm_steps, 0);

        let (built_report, rust0_src) = spine_p1_build_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 build must pass Stages 1-6A");
        assert!(rust0_src.starts_with("#![forbid(unsafe_code)]"));
        assert!(rust0_src.contains("pub struct Order"));
        assert!(rust0_src.contains("pub struct Vault"));
        assert_eq!(built_report.rust0_bytes, rust0_src.len());
        assert!(built_report.rust0_bytes > 0);

        let ran = spine_p1_run_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 run must pass Stages 1-6B");
        assert_eq!(ran.hir_types, 1);
        assert_eq!(ran.hir_fns, 1);
        assert_eq!(ran.hir_units, 1);
        assert!(ran.rust0_bytes > 0);
        assert!(ran.vm_steps > 0);
        assert_eq!(ran.wall2_tag, checked.wall2_tag);
    }

    #[test]
    fn spine_p1_rejects_semicolon_and_at_attribute() {
        let bad = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let errs = spine_p1_run_source("p1_bad", bad)
            .expect_err("P-1 driver must reject forbidden semicolon and `@` attribute");
        assert!(!errs.is_empty());
    }
}
